use std::hash::{Hash, Hasher};

const fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        i += 1;
    }
    hash
}

#[derive(Clone, Copy, Debug)]
pub struct Id {
    hash: u64,
}

impl Id {
    pub const fn new(name: &'static str) -> Id {
        Id {
            hash: fnv1a(name.as_bytes()),
        }
    }

    fn from_hash(hash: u64) -> Id {
        Id { hash }
    }
}

impl PartialEq for Id {
    fn eq(&self, other: &Id) -> bool {
        self.hash == other.hash
    }
}

impl Eq for Id {}

impl Hash for Id {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

pub trait IntoId {
    fn into_id(self) -> Id;
}

impl IntoId for Id {
    fn into_id(self) -> Id {
        self
    }
}

impl IntoId for &str {
    fn into_id(self) -> Id {
        Id::from_hash(fnv1a(self.as_bytes()))
    }
}

impl IntoId for String {
    fn into_id(self) -> Id {
        self.as_str().into_id()
    }
}

impl IntoId for &String {
    fn into_id(self) -> Id {
        self.as_str().into_id()
    }
}

// -- //

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_bytes_differ() {
        assert_ne!(fnv1a(b"a"), fnv1a(b"b"));
    }

    #[test]
    fn empty_is_the_offset_basis() {
        assert_eq!(fnv1a(b""), 0xcbf29ce484222325);
    }

    #[test]
    fn const_id() {
        const DARK: Id = Id::new("dark");
        assert_eq!(DARK, Id::new("dark"));
    }

    #[test]
    fn different_names_differ() {
        assert_ne!(Id::new("a"), Id::new("b"));
    }

    #[test]
    fn const_equals_runtime() {
        const DARK: Id = Id::new("dark");
        assert_eq!(DARK, "dark".into_id());
    }

    #[test]
    fn id_into_id_is_itself() {
        let id = Id::new("x");
        assert_eq!(id, id.into_id());
    }
}
