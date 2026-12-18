const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

/// FNV-1a over `bytes`, starting from `hash`.
const fn fnv1a_from(mut hash: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        i += 1;
    }
    hash
}

const fn fnv1a(bytes: &[u8]) -> u64 {
    fnv1a_from(FNV_OFFSET_BASIS, bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    /// Id of the `index`th child of this widget (positional ids).
    pub(crate) fn child(self, index: usize) -> Id {
        Id::from_hash(fnv1a_from(self.hash, &(index as u64).to_le_bytes()))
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

macro_rules! integer_into_id {
    ($($integer:ty),*) => {$(
        impl IntoId for $integer {
            fn into_id(self) -> Id {
                Id::from_hash(fnv1a(&(self as i128).to_le_bytes()))
            }
        }
    )*};
}

integer_into_id!(i32, i64, u32, u64, usize);

macro_rules! tuple_into_id {
    ($($part:ident: $index:tt),+) => {
        impl<$($part: IntoId),+> IntoId for ($($part,)+) {
            fn into_id(self) -> Id {
                let mut hash = FNV_OFFSET_BASIS;
                $(hash = fnv1a_from(hash, &self.$index.into_id().hash.to_le_bytes());)+
                Id::from_hash(hash)
            }
        }
    };
}

tuple_into_id!(First: 0, Second: 1);
tuple_into_id!(First: 0, Second: 1, Third: 2);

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

    #[test]
    fn child_ids_depend_on_parent_and_index() {
        let a = Id::new("a");
        let b = Id::new("b");
        assert_eq!(a.child(0), a.child(0));
        assert_ne!(a.child(0), a.child(1));
        assert_ne!(a.child(0), b.child(0));
    }

    #[test]
    fn the_same_number_gives_the_same_id_whatever_its_integer_type() {
        assert_eq!(7_i32.into_id(), 7_usize.into_id());
        assert_eq!(7_u32.into_id(), 7_i64.into_id());
        assert_ne!(7.into_id(), 8.into_id());
        assert_ne!((-1).into_id(), u64::MAX.into_id());
    }

    #[test]
    fn tuple_parts_count_in_order() {
        assert_ne!(("a", 1).into_id(), (1, "a").into_id());
        assert_ne!(("a", 1, 2).into_id(), ("a", 2, 1).into_id());
    }

    #[test]
    fn tuples_with_different_parts_differ() {
        assert_ne!(("row", 7).into_id(), ("row", 8).into_id());
        assert_eq!(("row", 7).into_id(), ("row", 7_usize).into_id());
    }

    #[test]
    fn tuple_parts_do_not_run_into_each_other() {
        assert_ne!(("ab", "").into_id(), ("a", "b").into_id());
    }
}
