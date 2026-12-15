//! Length-prefixed framing for the named-pipe transport.
//!
//! Every message is a 4-byte little-endian length followed by that many bytes of UTF-8 JSON
//! (API.md 2). The length is validated against [`MAX_MESSAGE_SIZE`] before any payload memory is
//! reserved.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::PipeError;

/// Largest accepted message payload: 16 MiB.
pub const MAX_MESSAGE_SIZE: u32 = 16 * 1024 * 1024;

/// Reads one length-prefixed frame.
///
/// Returns `Ok(None)` on a clean end of stream between frames. A partial header or payload is an
/// error. A length above [`MAX_MESSAGE_SIZE`] is rejected before allocating the payload buffer.
///
/// # Errors
/// Returns [`PipeError::MessageTooLarge`] for oversized frames and [`PipeError::Io`] for read
/// errors or truncated frames.
pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Vec<u8>>, PipeError> {
    let mut header = [0_u8; 4];
    let mut read = 0;
    while read < header.len() {
        let count = reader.read(&mut header[read..]).await?;
        if count == 0 {
            if read == 0 {
                return Ok(None);
            }
            return Err(PipeError::Io(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "the pipe closed in the middle of a frame header",
            )));
        }
        read += count;
    }

    let length = u32::from_le_bytes(header);
    if length > MAX_MESSAGE_SIZE {
        return Err(PipeError::MessageTooLarge {
            size: u64::from(length),
            limit: u64::from(MAX_MESSAGE_SIZE),
        });
    }

    // Allocation happens only after the length check above.
    let mut payload = vec![0_u8; length as usize];
    reader.read_exact(&mut payload).await?;
    Ok(Some(payload))
}

/// Writes one length-prefixed frame and flushes it.
///
/// # Errors
/// Returns [`PipeError::MessageTooLarge`] when the payload exceeds [`MAX_MESSAGE_SIZE`] and
/// [`PipeError::Io`] when writing fails.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    payload: &[u8],
) -> Result<(), PipeError> {
    let length = u32::try_from(payload.len()).map_err(|_| PipeError::MessageTooLarge {
        size: u64::try_from(payload.len()).unwrap_or(u64::MAX),
        limit: u64::from(MAX_MESSAGE_SIZE),
    })?;
    if length > MAX_MESSAGE_SIZE {
        return Err(PipeError::MessageTooLarge {
            size: u64::from(length),
            limit: u64::from(MAX_MESSAGE_SIZE),
        });
    }

    writer.write_all(&length.to_le_bytes()).await?;
    writer.write_all(payload).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[tokio::test]
    async fn rounds_trip_a_frame() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, br#"{"hello":"world"}"#)
            .await
            .expect("write frame");
        let mut cursor = Cursor::new(buffer);
        let payload = read_frame(&mut cursor)
            .await
            .expect("read frame")
            .expect("frame present");
        assert_eq!(payload, br#"{"hello":"world"}"#);
        assert!(read_frame(&mut cursor).await.expect("clean eof").is_none());
    }

    #[tokio::test]
    async fn rejects_an_oversized_length_before_reading_the_payload() {
        let oversized = MAX_MESSAGE_SIZE + 1;
        let mut cursor = Cursor::new(oversized.to_le_bytes().to_vec());
        let error = read_frame(&mut cursor).await.expect_err("must reject");
        match error {
            PipeError::MessageTooLarge { size, limit } => {
                assert_eq!(size, u64::from(oversized));
                assert_eq!(limit, u64::from(MAX_MESSAGE_SIZE));
            }
            other => panic!("wrong error: {other:?}"),
        }
        // The payload was never read: the cursor is still directly after the header.
        assert_eq!(cursor.position(), 4);
    }

    #[tokio::test]
    async fn rejects_a_truncated_header() {
        let mut cursor = Cursor::new(vec![1, 2]);
        let error = read_frame(&mut cursor).await.expect_err("must reject");
        assert!(matches!(error, PipeError::Io(_)));
    }

    #[tokio::test]
    async fn rejects_a_truncated_payload() {
        let mut bytes = 8_u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(b"abc");
        let mut cursor = Cursor::new(bytes);
        let error = read_frame(&mut cursor).await.expect_err("must reject");
        assert!(matches!(error, PipeError::Io(_)));
    }

    #[tokio::test]
    async fn refuses_to_write_an_oversized_frame() {
        let oversized = vec![0_u8; MAX_MESSAGE_SIZE as usize + 1];
        let mut sink = Vec::new();
        let error = write_frame(&mut sink, &oversized)
            .await
            .expect_err("must reject");
        assert!(matches!(error, PipeError::MessageTooLarge { .. }));
        assert!(sink.is_empty());
    }
}
