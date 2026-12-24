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

#[derive(Clone, Copy)]
pub struct Id {
    hash: u64,
    #[cfg(debug_assertions)]
    name: Option<&'static str>,
}

impl PartialEq for Id {
    fn eq(&self, other: &Id) -> bool {
        self.hash == other.hash
    }
}

impl Eq for Id {}

impl std::hash::Hash for Id {
    fn hash<State: std::hash::Hasher>(&self, state: &mut State) {
        self.hash.hash(state);
    }
}

impl std::fmt::Debug for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.name() {
            Some(name) => write!(f, "Id({name:?})"),
            None => write!(f, "Id(#{:016x})", self.hash),
        }
    }
}

impl Id {
    pub const fn new(name: &'static str) -> Id {
        Id {
            hash: fnv1a(name.as_bytes()),
            #[cfg(debug_assertions)]
            name: Some(name),
        }
    }

    pub(crate) fn from_hash(hash: u64) -> Id {
        Id {
            hash,
            #[cfg(debug_assertions)]
            name: None,
        }
    }

    fn named(hash: u64, name: impl FnOnce() -> Option<String>) -> Id {
        #[cfg(debug_assertions)]
        {
            Id {
                hash,
                name: name().and_then(|name| remember(&name)),
            }
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = name;
            Id::from_hash(hash)
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn name(&self) -> Option<&'static str> {
        self.name
    }

    #[cfg(not(debug_assertions))]
    pub(crate) fn name(&self) -> Option<&'static str> {
        None
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn to_hash(self) -> u64 {
        self.hash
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
        Id::named(fnv1a(self.as_bytes()), || Some(self.to_owned()))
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
                Id::named(fnv1a(&(self as i128).to_le_bytes()), || Some(self.to_string()))
            }
        }
    )*};
}

integer_into_id!(i32, i64, u32, u64, usize);

macro_rules! tuple_into_id {
    ($($part:ident: $index:tt),+) => {
        impl<$($part: IntoId),+> IntoId for ($($part,)+) {
            fn into_id(self) -> Id {
                let parts = [$(self.$index.into_id()),+];
                let hash = parts.iter().fold(FNV_OFFSET_BASIS, |hash, part| {
                    fnv1a_from(hash, &part.hash.to_le_bytes())
                });
                Id::named(hash, || {
                    let names: Option<Vec<&str>> = parts.iter().map(Id::name).collect();
                    names.map(|names| format!("({})", names.join(", ")))
                })
            }
        }
    };
}

tuple_into_id!(First: 0, Second: 1);
tuple_into_id!(First: 0, Second: 1, Third: 2);

#[cfg(debug_assertions)]
const NAME_LIMIT: usize = 10_000;

#[cfg(debug_assertions)]
struct Names {
    known: std::collections::HashSet<&'static str>,
    limit: usize,
}

#[cfg(debug_assertions)]
impl Names {
    fn remember(&mut self, name: &str) -> Option<&'static str> {
        if let Some(known) = self.known.get(name) {
            return Some(known);
        }
        if self.known.len() >= self.limit {
            return None;
        }
        let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
        self.known.insert(leaked);
        Some(leaked)
    }
}

#[cfg(debug_assertions)]
static NAMES: std::sync::Mutex<Option<Names>> = std::sync::Mutex::new(None);

#[cfg(debug_assertions)]
fn remember(name: &str) -> Option<&'static str> {
    let mut names = NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    names
        .get_or_insert_with(|| Names {
            known: std::collections::HashSet::new(),
            limit: NAME_LIMIT,
        })
        .remember(name)
}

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

    #[test]
    fn the_same_string_gives_equal_ids_from_a_const_or_a_runtime_string() {
        const SAVE: Id = Id::new("save");
        let runtime = String::from("sa") + "ve";
        assert_eq!(SAVE, runtime.as_str().into_id());
        assert_eq!(SAVE, runtime.into_id());
    }

    #[test]
    fn equality_and_hashing_ignore_the_name() {
        let named = Id::new("save");
        let unnamed = Id::from_hash(named.hash);
        assert_eq!(named, unnamed);
        let set: std::collections::HashSet<Id> = [named].into();
        assert!(set.contains(&unnamed));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_shows_the_name_when_known_and_the_hash_otherwise() {
        assert_eq!(format!("{:?}", Id::new("save")), "Id(\"save\")");
        assert_eq!(
            format!("{:?}", String::from("open").into_id()),
            "Id(\"open\")"
        );
        assert_eq!(format!("{:?}", ("row", 7).into_id()), "Id(\"(row, 7)\")");
        let positional = Id::new("root").child(0);
        assert_eq!(
            format!("{positional:?}"),
            format!("Id(#{:016x})", positional.hash)
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn names_past_the_limit_are_not_remembered() {
        let mut names = Names {
            known: std::collections::HashSet::new(),
            limit: 2,
        };
        assert_eq!(names.remember("a"), Some("a"));
        assert_eq!(names.remember("b"), Some("b"));
        assert_eq!(names.remember("c"), None);
        assert_eq!(names.remember("a"), Some("a"));
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn a_release_id_is_only_its_hash() {
        assert_eq!(std::mem::size_of::<Id>(), std::mem::size_of::<u64>());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_poisoned_name_set_still_remembers_names() {
        let poisoner = std::thread::spawn(|| {
            let _guard = NAMES.lock();
            panic!("poisoning the name set on purpose");
        });
        assert!(poisoner.join().is_err());
        assert!(NAMES.is_poisoned());
        assert_eq!(
            format!("{:?}", String::from("after poison").into_id()),
            "Id(\"after poison\")"
        );
    }
}
