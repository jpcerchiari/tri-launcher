//! Leitura do formato NBT, em que o jogo guarda mundos e servidores.

use std::collections::HashMap;

const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    Number(i64),
    Text(String),
    List(Vec<Tag>),
    Compound(HashMap<String, Tag>),
    /// Frações e vetores, que o launcher não usa.
    Other,
}

impl Tag {
    pub fn get(&self, name: &str) -> Option<&Tag> {
        match self {
            Self::Compound(fields) => fields.get(name),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<i64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Tag] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }
}

/// Lê o compound da raiz. `None` se os dados estiverem quebrados.
pub fn read(bytes: &[u8]) -> Option<Tag> {
    let mut reader = Reader(bytes);
    let kind = reader.byte()?;
    reader.text()?;
    (kind == 10).then(|| reader.tag(kind, 0))?
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn integer(&mut self, size: usize) -> Option<i64> {
        let bytes = self.take(size)?;
        let sign = if bytes[0] & 0x80 != 0 { -1 } else { 0 };
        Some(bytes.iter().fold(sign, |n, b| n << 8 | i64::from(*b)))
    }

    fn length(&mut self) -> Option<usize> {
        self.integer(4)?.max(0).try_into().ok()
    }

    fn text(&mut self) -> Option<String> {
        let size = usize::from(self.byte()?) << 8 | usize::from(self.byte()?);
        Some(decode(self.take(size)?))
    }

    fn tag(&mut self, kind: u8, depth: usize) -> Option<Tag> {
        if depth > MAX_DEPTH {
            return None;
        }
        let skip = |reader: &mut Self, count: usize| reader.take(count).map(|_| Tag::Other);
        match kind {
            1..=4 => self.integer(1 << (kind - 1)).map(Tag::Number),
            5 => skip(self, 4),
            6 => skip(self, 8),
            7 | 11 | 12 => {
                let size = match kind {
                    7 => 1,
                    11 => 4,
                    _ => 8,
                };
                let count = self.length()?;
                skip(self, count.checked_mul(size)?)
            }
            8 => self.text().map(Tag::Text),
            9 => {
                let kind = self.byte()?;
                let count = self.length()?;
                if kind == 0 {
                    return Some(Tag::List(Vec::new()));
                }
                (0..count)
                    .map(|_| self.tag(kind, depth + 1))
                    .collect::<Option<_>>()
                    .map(Tag::List)
            }
            10 => {
                let mut fields = HashMap::new();
                loop {
                    let kind = self.byte()?;
                    if kind == 0 {
                        return Some(Tag::Compound(fields));
                    }
                    let name = self.text()?;
                    fields.insert(name, self.tag(kind, depth + 1)?);
                }
            }
            _ => None,
        }
    }
}

/// O Java escreve emojis como dois pares substitutos, inválidos em UTF-8.
fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut units = Vec::new();
    let mut rest = bytes;
    while let Some(&first) = rest.first() {
        let size = match first {
            0..0x80 => 1,
            0x80..0xE0 => 2,
            _ => 3,
        };
        let Some((head, tail)) = rest.split_at_checked(size) else {
            break;
        };
        let low = |i: usize| u16::from(head[i] & 0x3F);
        units.push(match size {
            1 => u16::from(first),
            2 => u16::from(first & 0x1F) << 6 | low(1),
            _ => u16::from(first & 0x0F) << 12 | low(1) << 6 | low(2),
        });
        rest = tail;
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn text(text: &str) -> Vec<u8> {
        let mut out = (text.len() as u16).to_be_bytes().to_vec();
        out.extend(text.as_bytes());
        out
    }

    pub fn field(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
        [&[kind], text(name).as_slice(), value].concat()
    }

    pub fn string(name: &str, value: &str) -> Vec<u8> {
        field(8, name, &text(value))
    }

    #[test]
    fn reads_every_kind_and_refuses_broken_data() {
        let data = [
            field(1, "byte", &[0xFF]),
            field(4, "long", &1_700_000_000_000_i64.to_be_bytes()),
            field(6, "double", &[0; 8]),
            field(11, "ints", &[0, 0, 0, 1, 0, 0, 0, 9]),
            field(9, "empty", &[0, 0, 0, 0, 0]),
            field(9, "list", &[3, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2]),
            string("name", "São João"),
            vec![0],
        ]
        .concat();
        let root = field(10, "", &data);
        let tag = read(&root).unwrap();
        assert_eq!(tag.get("byte"), Some(&Tag::Number(-1)));
        assert_eq!(
            tag.get("long").and_then(Tag::number),
            Some(1_700_000_000_000)
        );
        assert_eq!(tag.get("name").and_then(Tag::text), Some("São João"));
        assert_eq!(
            tag.get("list").unwrap().list(),
            [Tag::Number(1), Tag::Number(2)]
        );
        for size in 0..root.len() {
            assert_eq!(read(&root[..size]), None);
        }
        let deep = [vec![10, 0, 0, 9, 0, 0], [9, 0, 0, 0, 1].repeat(5000)].concat();
        assert_eq!(read(&deep), None);
    }

    #[test]
    fn reads_java_emojis() {
        assert_eq!(decode(&[b'a', 0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]), "a😀");
    }
}
