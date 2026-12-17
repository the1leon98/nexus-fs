//! Minimal Server-Sent Events parser for OpenAI-compatible streaming (D-147, S7-02).
//!
//! It works on raw byte chunks, so an event may be split at any byte or character boundary.
//! Supported fields: `data` lines (one event per empty line), comments starting with `:` and the
//! sentinel `[DONE]`. Other fields are ignored.

use std::fmt;

/// Largest accepted single SSE line (without the line break). Longer lines fail instead of
/// growing memory without bound (S7-02 review, S7-03).
pub const MAX_SSE_LINE_BYTES: usize = 64 * 1024;

/// One parsed event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseEvent {
    /// A complete `data:` payload (multiple data lines are joined with `\n`).
    Data(String),
    /// The stream sent `data: [DONE]`.
    Done,
}

/// Invalid or oversized data in the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SseError {
    /// A complete line is not valid UTF-8.
    InvalidUtf8,
    /// A line exceeds [`MAX_SSE_LINE_BYTES`].
    LineTooLarge,
}

impl fmt::Display for SseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 => formatter.write_str("the event stream is not valid UTF-8"),
            Self::LineTooLarge => {
                formatter.write_str("an event stream line exceeds the size limit")
            }
        }
    }
}

impl std::error::Error for SseError {}

/// Incremental SSE parser.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    data: Vec<String>,
}

impl SseParser {
    /// Creates an empty parser.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a raw chunk and returns all events that completed.
    ///
    /// # Errors
    /// Returns [`SseError`] when a line is not valid UTF-8 or exceeds [`MAX_SSE_LINE_BYTES`].
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<SseEvent>, SseError> {
        let mut events = Vec::new();
        let mut rest = chunk;
        while !rest.is_empty() {
            if let Some(position) = rest.iter().position(|byte| *byte == b'\n') {
                self.append_to_line(&rest[..position])?;
                self.process_buffered_line(&mut events)?;
                rest = &rest[position + 1..];
            } else {
                self.append_to_line(rest)?;
                rest = &[];
            }
        }
        Ok(events)
    }

    /// Finishes the stream, treating a non-empty remainder as a last line.
    ///
    /// # Errors
    /// Returns [`SseError`] when the remainder is not valid UTF-8 or exceeds the line limit.
    pub fn finish(&mut self) -> Result<Vec<SseEvent>, SseError> {
        let mut events = Vec::new();
        if !self.buffer.is_empty() {
            self.process_buffered_line(&mut events)?;
        }
        self.dispatch(&mut events);
        Ok(events)
    }

    fn append_to_line(&mut self, bytes: &[u8]) -> Result<(), SseError> {
        if self.buffer.len().saturating_add(bytes.len()) > MAX_SSE_LINE_BYTES {
            return Err(SseError::LineTooLarge);
        }
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    fn process_buffered_line(&mut self, events: &mut Vec<SseEvent>) -> Result<(), SseError> {
        let line = std::mem::take(&mut self.buffer);
        let line = line.strip_suffix(b"\r").unwrap_or(&line);
        self.process_line(line, events)
    }

    fn process_line(&mut self, line: &[u8], events: &mut Vec<SseEvent>) -> Result<(), SseError> {
        let text = std::str::from_utf8(line).map_err(|_| SseError::InvalidUtf8)?;
        if text.is_empty() {
            self.dispatch(events);
            return Ok(());
        }
        if text.starts_with(':') {
            return Ok(());
        }
        let (field, value) = match text.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (text, ""),
        };
        if field == "data" {
            // SSE allows an optional BOM on the first line; strip it defensively.
            self.data
                .push(value.trim_start_matches('\u{feff}').to_owned());
        }
        Ok(())
    }

    fn dispatch(&mut self, events: &mut Vec<SseEvent>) {
        if self.data.is_empty() {
            return;
        }
        let joined = self.data.join("\n");
        self.data.clear();
        if joined.trim() == "[DONE]" {
            events.push(SseEvent::Done);
        } else {
            events.push(SseEvent::Data(joined));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_and_ignores_comments_and_empty_lines() {
        let mut parser = SseParser::new();
        let events = parser
            .push(b": keep-alive\n\ndata: {\"a\":1}\n\ndata: {\"b\":2}\n\n")
            .unwrap();
        assert_eq!(
            events,
            vec![
                SseEvent::Data("{\"a\":1}".to_owned()),
                SseEvent::Data("{\"b\":2}".to_owned()),
            ]
        );
    }

    #[test]
    fn parses_done_and_crlf() {
        let mut parser = SseParser::new();
        let events = parser
            .push(b"data: {\"a\":1}\r\n\r\ndata: [DONE]\r\n\r\n")
            .unwrap();
        assert_eq!(
            events,
            vec![SseEvent::Data("{\"a\":1}".to_owned()), SseEvent::Done]
        );
    }

    #[test]
    fn handles_payload_split_at_every_byte_and_multibyte_characters() {
        let payload = "data: {\"content\":\"grüße 😀\"}\n\n".as_bytes();
        for split in 0..=payload.len() {
            let mut parser = SseParser::new();
            let mut events = parser.push(&payload[..split]).unwrap();
            events.extend(parser.push(&payload[split..]).unwrap());
            events.extend(parser.finish().unwrap());
            assert_eq!(
                events,
                vec![SseEvent::Data("{\"content\":\"grüße 😀\"}".to_owned())],
                "split at byte {split}"
            );
        }
    }

    #[test]
    fn joins_multiple_data_lines_and_flushes_at_eof() {
        let mut parser = SseParser::new();
        let mut events = parser.push(b"data: line1\ndata: line2\n").unwrap();
        events.extend(parser.finish().unwrap());
        assert_eq!(events, vec![SseEvent::Data("line1\nline2".to_owned())]);

        let mut parser = SseParser::new();
        let mut events = parser.push(b"data: no-newline").unwrap();
        events.extend(parser.finish().unwrap());
        assert_eq!(events, vec![SseEvent::Data("no-newline".to_owned())]);
    }

    #[test]
    fn rejects_invalid_utf8() {
        let mut parser = SseParser::new();
        assert_eq!(
            parser.push(&[0xFF, 0xFE, b'\n']).unwrap_err(),
            SseError::InvalidUtf8
        );
    }

    #[test]
    fn rejects_oversized_lines_without_buffering_them() {
        let mut parser = SseParser::new();
        assert_eq!(
            parser
                .push(&vec![b'a'; MAX_SSE_LINE_BYTES + 1])
                .unwrap_err(),
            SseError::LineTooLarge
        );
        // A line of exactly the limit followed by a newline is still accepted.
        let mut at_limit = vec![b':'; MAX_SSE_LINE_BYTES];
        at_limit.push(b'\n');
        assert!(parser.push(&at_limit).unwrap().is_empty());
    }
}
