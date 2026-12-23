use std::io;

/// Collects bytes into lines, and refuses lines longer than `max`.
#[derive(Debug)]
pub struct Lines {
    buffer: Vec<u8>,
    max: usize,
}

impl Lines {
    pub fn new(max: usize) -> Self {
        Self {
            buffer: Vec::new(),
            max,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole line without its newline.
    pub fn pop(&mut self) -> io::Result<Option<Vec<u8>>> {
        let end = self.buffer.iter().position(|&b| b == b'\n');
        if end.unwrap_or(self.buffer.len()) > self.max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "message too long",
            ));
        }
        Ok(end.map(|end| {
            let mut line: Vec<u8> = self.buffer.drain(..=end).collect();
            line.pop();
            line
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_and_limits() {
        let mut l = Lines::new(8);
        l.push(b"ab");
        assert_eq!(l.pop().unwrap(), None);
        l.push(b"c\nde\n");
        assert_eq!(l.pop().unwrap(), Some(b"abc".to_vec()));
        assert_eq!(l.pop().unwrap(), Some(b"de".to_vec()));
        assert_eq!(l.pop().unwrap(), None);
        l.push(b"123456789");
        assert!(l.pop().is_err());
        let mut l = Lines::new(8);
        l.push(b"123456789\n");
        assert!(l.pop().is_err());
    }
}
