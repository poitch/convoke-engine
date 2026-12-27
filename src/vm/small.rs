//! The containers objects are made of. A game has tens of thousands of them, most with nothing or
//! one thing in them, so each is a single pointer, and nothing is stored for what is not there.
use super::*;
use std::alloc::{alloc, dealloc, handle_alloc_error, realloc, Layout};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut, Index, IndexMut};

/// A `Vec` that is one pointer, with its length kept beside its items.
#[repr(transparent)]
pub struct Thin<T>(*mut Head, PhantomData<T>);
#[repr(C, align(8))]
struct Head {
    len: u32,
    cap: u32,
}
// It owns its items as a `Vec` does.
unsafe impl<T: Send> Send for Thin<T> {}
unsafe impl<T: Sync> Sync for Thin<T> {}

impl<T> Thin<T> {
    pub const fn new() -> Thin<T> {
        const { assert!(align_of::<T>() <= 8 && size_of::<T>() > 0) };
        Thin(std::ptr::null_mut(), PhantomData)
    }
    fn layout(cap: usize) -> Layout {
        Layout::array::<T>(cap).and_then(|a| Layout::new::<Head>().extend(a)).unwrap().0
    }
    fn items(&self) -> *mut T {
        // Right after the head, which is as strictly aligned as any item.
        unsafe { self.0.add(1).cast() }
    }
    pub fn capacity(&self) -> usize {
        if self.0.is_null() { 0 } else { unsafe { (*self.0).cap as usize } }
    }
    /// Makes room for exactly this many, which must be no fewer than there are.
    fn resize(&mut self, cap: usize) {
        let was = self.capacity();
        debug_assert!(cap >= self.len());
        if cap == was {
            return;
        }
        unsafe {
            if cap == 0 {
                dealloc(self.0.cast(), Self::layout(was));
                self.0 = std::ptr::null_mut();
                return;
            }
            let to = Self::layout(cap);
            let p = if was == 0 { alloc(to) } else { realloc(self.0.cast(), Self::layout(was), to.size()) };
            if p.is_null() {
                handle_alloc_error(to);
            }
            self.0 = p.cast();
            if was == 0 {
                (*self.0).len = 0;
            }
            (*self.0).cap = u32::try_from(cap).expect("too long a list");
        }
    }
    fn room(&mut self) {
        if self.len() == self.capacity() {
            self.resize((self.len() * 2).max(2));
        }
    }
    pub fn push(&mut self, x: T) {
        self.insert(self.len(), x);
    }
    pub fn insert(&mut self, i: usize, x: T) {
        let n = self.len();
        assert!(i <= n, "insertion at {i} of {n}");
        self.room();
        unsafe {
            let p = self.items().add(i);
            std::ptr::copy(p, p.add(1), n - i);
            p.write(x);
            (*self.0).len = n as u32 + 1;
        }
    }
    pub fn remove(&mut self, i: usize) -> T {
        let n = self.len();
        assert!(i < n, "removal at {i} of {n}");
        unsafe {
            let p = self.items().add(i);
            let x = p.read();
            std::ptr::copy(p.add(1), p, n - i - 1);
            (*self.0).len = n as u32 - 1;
            x
        }
    }
    pub fn pop(&mut self) -> Option<T> {
        self.len().checked_sub(1).map(|i| self.remove(i))
    }
    pub fn clear(&mut self) {
        *self = Thin::<T>::new();
    }
    pub fn trim(&mut self) {
        self.resize(self.len());
    }
    pub fn loose(&self) -> bool {
        self.capacity() > self.len()
    }
    pub fn into_vec(self) -> Vec<T> {
        let n = self.len();
        let mut out = Vec::with_capacity(n);
        unsafe {
            if n > 0 {
                std::ptr::copy_nonoverlapping(self.items(), out.as_mut_ptr(), n);
                // They are the other's now.
                (*self.0).len = 0;
                out.set_len(n);
            }
        }
        out
    }
    /// Changes this by way of a `Vec`, for what is seldom done.
    pub fn with<R>(&mut self, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
        let mut v = std::mem::take(self).into_vec();
        let r = f(&mut v);
        *self = v.into();
        r
    }
    pub fn bytes(&self) -> usize {
        if self.0.is_null() { 0 } else { Self::layout(self.capacity()).size().next_multiple_of(16) }
    }
}
impl<T> Drop for Thin<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                std::ptr::drop_in_place(&mut **self as *mut [T]);
                dealloc(self.0.cast(), Self::layout(self.capacity()));
            }
        }
    }
}
impl<T> Default for Thin<T> {
    fn default() -> Self {
        Thin::new()
    }
}
impl<T> Deref for Thin<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] {
        if self.0.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(self.items(), (*self.0).len as usize) } }
    }
}
impl<T> DerefMut for Thin<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        if self.0.is_null() { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(self.items(), (*self.0).len as usize) } }
    }
}
impl<T> From<Vec<T>> for Thin<T> {
    fn from(mut v: Vec<T>) -> Self {
        let mut out = Thin::new();
        let n = v.len();
        if n > 0 {
            out.resize(n);
            unsafe {
                std::ptr::copy_nonoverlapping(v.as_ptr(), out.items(), n);
                v.set_len(0);
                (*out.0).len = n as u32;
            }
        }
        out
    }
}
impl<T, const N: usize> From<[T; N]> for Thin<T> {
    fn from(v: [T; N]) -> Self {
        Vec::from(v).into()
    }
}
impl<T> FromIterator<T> for Thin<T> {
    fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self {
        i.into_iter().collect::<Vec<T>>().into()
    }
}
impl<T: Clone> Clone for Thin<T> {
    fn clone(&self) -> Self {
        let mut out = Thin::<T>::new();
        if !self.is_empty() {
            out.resize(self.len());
            for (i, x) in self.iter().enumerate() {
                // Counted one by one, so that nothing is lost if a copy fails.
                unsafe {
                    out.items().add(i).write(x.clone());
                    (*out.0).len = i as u32 + 1;
                }
            }
        }
        out
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for Thin<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        (**self).fmt(f)
    }
}
impl<T: PartialEq> PartialEq for Thin<T> {
    fn eq(&self, o: &Self) -> bool {
        **self == **o
    }
}
impl<T: Eq> Eq for Thin<T> {}
impl<T: std::hash::Hash> std::hash::Hash for Thin<T> {
    fn hash<S: std::hash::Hasher>(&self, h: &mut S) {
        (**self).hash(h)
    }
}
impl<T: Ord> PartialOrd for Thin<T> {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl<T: Ord> Ord for Thin<T> {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (**self).cmp(&**o)
    }
}

/// A value in eight bytes, the way a field keeps it.
///
/// The lowest three bits say what the rest is. With zero, the next five are the kind of a small value,
/// which is in the upper half; so a null is all zeros.
#[repr(transparent)]
struct Packed(u64);
mod bits {
    pub const STR: u64 = 1;
    pub const FUN: u64 = 2;
    pub const LONG: u64 = 3;
    pub const DBL: u64 = 4;
    pub const ENUM: u64 = 5;
    /// A long that fits in what is left.
    pub const SHORT: u64 = 6;

    pub const BOOL: u64 = 1 << 3;
    pub const INT: u64 = 2 << 3;
    pub const CHAR: u64 = 3 << 3;
    pub const ID: u64 = 4 << 3;
    pub const OBJ: u64 = 5 << 3;
    pub const CLASS: u64 = 6 << 3;
}
// It holds what a `V` can hold.
unsafe impl Send for Packed {}
unsafe impl Sync for Packed {}
impl Packed {
    #[inline]
    fn new(v: V) -> Packed {
        let small = |k: u64, n: u32| Packed((n as u64) << 32 | k);
        match v {
            V::Null => Packed(0),
            V::Bool(b) => small(bits::BOOL, b as u32),
            V::Int(n) => small(bits::INT, n as u32),
            V::Char(c) => small(bits::CHAR, c as u32),
            V::Id(n) => small(bits::ID, n),
            V::Obj(h) => small(bits::OBJ, h.0),
            V::Class(c) => small(bits::CLASS, c),
            V::Enum(c, i) => Packed((c as u64) << 32 | (i as u64) << 16 | bits::ENUM),
            V::Str(x) => Packed(Arc::into_raw(x) as u64 | bits::STR),
            V::Fun(x) => Packed(Arc::into_raw(x) as u64 | bits::FUN),
            V::Long(n) if n << 3 >> 3 == n => Packed((n << 3) as u64 | bits::SHORT),
            V::Long(n) => Packed(Box::into_raw(Box::new(n)) as u64 | bits::LONG),
            V::Dbl(n) => Packed(Box::into_raw(Box::new(n)) as u64 | bits::DBL),
        }
    }
    #[inline]
    fn ptr<T>(&self) -> *const T {
        const { assert!(align_of::<T>() >= 8) };
        (self.0 & !7) as *const T
    }
    #[inline]
    fn get(&self) -> V {
        let n = (self.0 >> 32) as u32;
        // What a pointer leads to is held by this as long as this is there.
        match self.0 & 7 {
            0 => match self.0 & 0xFF {
                0 => V::Null,
                bits::BOOL => V::Bool(n != 0),
                bits::INT => V::Int(n as i32),
                bits::CHAR => V::Char(char::from_u32(n).unwrap_or_default()),
                bits::ID => V::Id(n),
                bits::OBJ => V::Obj(H(n)),
                _ => V::Class(n),
            },
            bits::ENUM => V::Enum(n, (self.0 >> 16) as u16),
            bits::STR => V::Str(unsafe {
                Arc::increment_strong_count(self.ptr::<String>());
                Arc::from_raw(self.ptr())
            }),
            bits::FUN => V::Fun(unsafe {
                Arc::increment_strong_count(self.ptr::<Fun>());
                Arc::from_raw(self.ptr())
            }),
            bits::LONG => V::Long(unsafe { *self.ptr() }),
            bits::DBL => V::Dbl(unsafe { *self.ptr() }),
            _ => V::Long(self.0 as i64 >> 3),
        }
    }
    /// Whether something has to be done to copy this or let go of it.
    #[inline]
    fn owns(&self) -> bool {
        matches!(self.0 & 7, bits::STR..=bits::DBL)
    }
    #[inline]
    fn refs(&self, see: &mut impl FnMut(H)) {
        if self.0 & 0xFF == bits::OBJ {
            see(H((self.0 >> 32) as u32));
        } else if self.0 & 7 == bits::FUN {
            unsafe { (*self.ptr::<Fun>()).values().iter().for_each(|v| v.refs(see)) }
        }
    }
}
impl Clone for Packed {
    #[inline]
    fn clone(&self) -> Packed {
        if self.owns() { Packed::new(self.get()) } else { Packed(self.0) }
    }
}
impl Drop for Packed {
    #[inline]
    fn drop(&mut self) {
        if self.owns() {
            unsafe {
                match self.0 & 7 {
                    bits::STR => drop(Arc::<String>::from_raw(self.ptr())),
                    bits::FUN => drop(Arc::<Fun>::from_raw(self.ptr())),
                    bits::LONG => drop(Box::from_raw(self.ptr::<i64>() as *mut i64)),
                    _ => drop(Box::from_raw(self.ptr::<f64>() as *mut f64)),
                }
            }
        }
    }
}

/// The fields of an object.
#[derive(Clone, Default)]
pub struct Fields(Thin<Packed>);
impl Fields {
    #[inline]
    pub fn at(&self, i: usize) -> V {
        self.0[i].get()
    }
    pub fn get(&self, i: usize) -> Option<V> {
        self.0.get(i).map(Packed::get)
    }
    #[inline]
    pub fn set(&mut self, i: usize, v: V) {
        self.0[i] = Packed::new(v);
    }
    /// Copies one field of another object into one of this.
    #[inline]
    pub fn copy(&mut self, i: usize, from: &Fields, k: usize) {
        self.0[i] = from.0[k].clone();
    }
    pub fn first(&self, n: usize) -> Fields {
        Fields(self.0[..n].iter().cloned().collect())
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = V> + '_ {
        self.0.iter().map(Packed::get)
    }
    pub fn to_vec(&self) -> Vec<V> {
        self.iter().collect()
    }
    #[inline]
    pub fn refs(&self, see: &mut impl FnMut(H)) {
        self.0.iter().for_each(|p| p.refs(see));
    }
    pub fn change(&mut self, mut f: impl FnMut(V) -> V) {
        self.0.iter_mut().for_each(|p| *p = Packed::new(f(p.get())));
    }
    /// Swaps the objects these name for others.
    pub fn place(&mut self, to: &impl Fn(H) -> H) {
        for p in self.0.iter_mut() {
            if p.0 & 0xFF == bits::OBJ {
                *p = Packed::new(V::Obj(to(H((p.0 >> 32) as u32))));
            } else if p.0 & 7 == bits::FUN {
                *p = Packed::new(p.get().moved(to));
            }
        }
    }
    pub fn bytes(&self) -> usize {
        self.0.bytes()
    }
}
impl From<Vec<V>> for Fields {
    fn from(v: Vec<V>) -> Fields {
        Fields(v.into_iter().map(Packed::new).collect())
    }
}
impl<const N: usize> From<[V; N]> for Fields {
    fn from(v: [V; N]) -> Fields {
        Fields(v.into_iter().map(Packed::new).collect())
    }
}
impl std::fmt::Debug for Fields {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

type Entry = (K, (V, V));
type Many = IndexMap<K, (V, V), FxBuildHasher>;
/// As many as are looked through one by one.
const FEW: usize = 8;

/// A map in the order things were put in. It is a list until it has many things in it.
pub struct Omap(*mut u8);
const _: () = assert!(size_of::<Omap>() == size_of::<Thin<Entry>>() && align_of::<Many>() > 1);
// It owns its entries.
unsafe impl Send for Omap {}
unsafe impl Sync for Omap {}
enum Rep<A, B> {
    Few(A),
    Many(B),
}
impl Omap {
    /// An odd pointer is to a map, one more than where it is. Any other is a list.
    #[inline]
    fn rep(&self) -> Rep<&Thin<Entry>, &Many> {
        if self.0 as usize & 1 == 1 {
            Rep::Many(unsafe { &*self.0.sub(1).cast() })
        } else {
            Rep::Few(unsafe { &*(self as *const Omap).cast() })
        }
    }
    #[inline]
    fn rep_mut(&mut self) -> Rep<&mut Thin<Entry>, &mut Many> {
        if self.0 as usize & 1 == 1 {
            Rep::Many(unsafe { &mut *self.0.sub(1).cast() })
        } else {
            Rep::Few(unsafe { &mut *(self as *mut Omap).cast() })
        }
    }
    fn of_few(l: Thin<Entry>) -> Omap {
        let p = l.0;
        std::mem::forget(l);
        Omap(p.cast())
    }
    fn of_many(m: Many) -> Omap {
        Omap(unsafe { Box::into_raw(Box::new(m)).cast::<u8>().add(1) })
    }
    fn parts(&self) -> (&[Entry], Option<&Many>) {
        match self.rep() {
            Rep::Few(l) => (l, None),
            Rep::Many(m) => (&[], Some(m)),
        }
    }
    fn into_entries(mut self) -> Vec<Entry> {
        match self.rep_mut() {
            Rep::Few(l) => std::mem::take(l).into_vec(),
            Rep::Many(m) => std::mem::take(m).into_iter().collect(),
        }
    }
    pub fn len(&self) -> usize {
        let (few, many) = self.parts();
        many.map_or(few.len(), |m| m.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &(V, V))> {
        let (few, many) = self.parts();
        few.iter().map(|e| (&e.0, &e.1)).chain(many.into_iter().flat_map(|m| m.iter()))
    }
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|e| e.0)
    }
    pub fn values(&self) -> impl Iterator<Item = &(V, V)> {
        self.iter().map(|e| e.1)
    }
    pub fn at(&self, i: usize) -> Option<(&K, &(V, V))> {
        match self.rep() {
            Rep::Few(l) => l.get(i).map(|e| (&e.0, &e.1)),
            Rep::Many(m) => m.get_index(i),
        }
    }
    pub fn first(&self) -> Option<&(V, V)> {
        self.at(0).map(|e| e.1)
    }
    pub fn last(&self) -> Option<&(V, V)> {
        self.at(self.len().wrapping_sub(1)).map(|e| e.1)
    }
    pub fn find(&self, k: &K) -> Option<usize> {
        match self.rep() {
            Rep::Few(l) => l.iter().position(|e| e.0 == *k),
            Rep::Many(m) => m.get_index_of(k),
        }
    }
    pub fn get(&self, k: &K) -> Option<&(V, V)> {
        match self.rep() {
            Rep::Few(l) => l.iter().find(|e| e.0 == *k).map(|e| &e.1),
            Rep::Many(m) => m.get(k),
        }
    }
    /// Puts something in at the end, or where that key is already.
    pub fn insert(&mut self, k: K, v: (V, V)) {
        match self.rep_mut() {
            Rep::Many(m) => {
                m.insert(k, v);
            }
            Rep::Few(l) => match l.iter().position(|e| e.0 == k) {
                Some(i) => l[i].1 = v,
                None if l.len() < FEW => l.push((k, v)),
                None => {
                    let mut all = std::mem::take(l).into_vec();
                    all.push((k, v));
                    *self = Omap::of_many(all.into_iter().collect());
                }
            },
        }
    }
    /// Files something under another key, unless there is something there already.
    pub fn refile(&mut self, i: usize, k: K) {
        if self.find(&k).is_some() {
            return;
        }
        match self.rep_mut() {
            Rep::Few(l) => l[i].0 = k,
            Rep::Many(m) => {
                let _ = m.replace_index(i, k);
            }
        }
    }
    pub fn remove(&mut self, i: usize) -> (V, V) {
        match self.rep_mut() {
            Rep::Few(l) => l.remove(i).1,
            Rep::Many(m) => m.shift_remove_index(i).unwrap().1,
        }
    }
    pub fn retain(&mut self, mut keep: impl FnMut() -> bool) {
        match self.rep_mut() {
            Rep::Few(l) => l.with(|v| v.retain(|_| keep())),
            Rep::Many(m) => m.retain(|_, _| keep()),
        }
    }
    pub fn clear(&mut self) {
        *self = Omap::default();
    }
    pub fn loose(&self) -> bool {
        match self.rep() {
            Rep::Few(l) => l.loose(),
            Rep::Many(m) => m.len() <= FEW || m.capacity() > m.len() * 2,
        }
    }
    pub fn trim(&mut self) {
        match self.rep_mut() {
            Rep::Few(l) => l.trim(),
            Rep::Many(m) if m.len() <= FEW => *self = std::mem::take(self).into_entries().into_iter().collect(),
            Rep::Many(m) => m.shrink_to_fit(),
        }
    }
    /// Swaps the objects these name for others.
    pub fn place(&mut self, to: &impl Fn(H) -> H) {
        let all = std::mem::take(self).into_entries();
        *self = all.into_iter().map(|(k, (a, b))| (k.moved(to), (a.moved(to), b.moved(to)))).collect();
    }
    pub fn bytes(&self) -> usize {
        match self.rep() {
            Rep::Few(l) => l.bytes(),
            Rep::Many(m) => size_of::<Many>() + m.capacity() * (size_of::<Entry>() + 8) + (m.capacity() * 8 / 7 + 1).next_power_of_two() * 9,
        }
    }
}
impl Default for Omap {
    fn default() -> Self {
        Omap(std::ptr::null_mut())
    }
}
impl Drop for Omap {
    fn drop(&mut self) {
        match self.rep_mut() {
            Rep::Few(l) => drop(std::mem::take(l)),
            Rep::Many(m) => drop(unsafe { Box::from_raw(m as *mut Many) }),
        }
    }
}
impl Clone for Omap {
    fn clone(&self) -> Self {
        match self.rep() {
            Rep::Few(l) => Omap::of_few(l.clone()),
            Rep::Many(m) => Omap::of_many(m.clone()),
        }
    }
}
impl FromIterator<Entry> for Omap {
    fn from_iter<I: IntoIterator<Item = Entry>>(i: I) -> Self {
        let i = i.into_iter();
        if i.size_hint().0 > FEW {
            let m: Many = i.collect();
            return if m.len() > FEW { Omap::of_many(m) } else { m.into_iter().collect() };
        }
        let mut out = Omap::default();
        i.for_each(|(k, v)| out.insert(k, v));
        out
    }
}
impl Index<usize> for Omap {
    type Output = (V, V);
    fn index(&self, i: usize) -> &(V, V) {
        self.at(i).unwrap().1
    }
}
impl IndexMut<usize> for Omap {
    fn index_mut(&mut self, i: usize) -> &mut (V, V) {
        match self.rep_mut() {
            Rep::Few(l) => &mut l[i].1,
            Rep::Many(m) => &mut m[i],
        }
    }
}
impl std::fmt::Debug for Omap {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_what_they_are_meant_to_be() {
        assert_eq!((size_of::<Fields>(), size_of::<Omap>(), size_of::<Thin<V>>(), size_of::<K>()), (8, 8, 8, 16));
        assert_eq!((size_of::<Base>(), size_of::<Obj>(), size_of::<Option<Obj>>()), (16, 32, 32));
    }

    #[test]
    fn a_field_gives_back_what_it_was_given() {
        let text = Arc::new("text".to_string());
        let fun = Arc::new(Fun { k: FunK::Lib(Sym(3), vec![V::Obj(H(9))]), iface: 0 });
        let all = [
            V::Null, V::Bool(true), V::Bool(false), V::Int(-1), V::Int(i32::MIN), V::Int(i32::MAX), V::Char('é'), V::Char('😀'), V::Id(u32::MAX), V::Obj(H(0)), V::Obj(H(u32::MAX)),
            V::Class(7), V::Enum(u32::MAX, u16::MAX), V::Enum(0, 0), V::Long(0), V::Long(-1), V::Long(i64::MIN), V::Long(i64::MAX), V::Long(1 << 60), V::Long((1 << 60) - 1), V::Long(-1 << 60),
            V::Long((-1 << 60) - 1), V::Dbl(-0.5), V::Dbl(f64::INFINITY), V::Str(text.clone()), V::Fun(fun.clone()),
        ];
        let mut f: Fields = all.to_vec().into();
        let shown = format!("{all:?}");
        assert_eq!(format!("{f:?}"), shown);
        let g = f.clone();
        for i in 0..f.len() {
            f.set(i, V::Null);
            f.copy(i, &g, i);
        }
        assert_eq!(format!("{f:?}"), shown);
        let mut seen = vec![];
        f.refs(&mut |h| seen.push(h.0));
        assert_eq!(seen, [0, u32::MAX, 9]);
        // `all`, `f`, `g` and here.
        assert_eq!((Arc::strong_count(&text), Arc::strong_count(&fun)), (4, 4));
        drop((f, g));
        assert_eq!((Arc::strong_count(&text), Arc::strong_count(&fun)), (2, 2));
    }

    #[test]
    fn a_thin_list_does_what_a_vec_does() {
        let mut rng = Heap::default();
        let text = Arc::new(0);
        for _ in 0..50 {
            let (mut a, mut b): (Thin<Arc<i32>>, Vec<Arc<i32>>) = Default::default();
            for n in 0..200 {
                let x = Arc::new(n);
                let i = rng.random() as usize % (b.len() + 1);
                match rng.random() % 9 {
                    0..=2 => (a.push(x.clone()), b.push(x)).0,
                    3 => (a.insert(i, x.clone()), b.insert(i, x)).0,
                    4 if i < b.len() => assert_eq!(a.remove(i), b.remove(i)),
                    5 => assert_eq!(a.pop(), b.pop()),
                    6 => a.trim(),
                    7 => a = a.clone(),
                    _ => a.with(|v| v.push(text.clone())),
                }
                if b.len() < a.len() {
                    b.push(text.clone());
                }
                assert_eq!(*a, *b);
                assert!(a.capacity() >= a.len());
            }
            assert_eq!(a.into_vec(), b);
        }
        assert_eq!(Arc::strong_count(&text), 1);
    }

    #[test]
    fn a_map_does_what_an_ordered_map_does() {
        let mut rng = Heap::default();
        let text = Arc::new("x".to_string());
        for most in [3, 9, 40] {
            let (mut a, mut b) = (Omap::default(), Many::default());
            for n in 0..2000 {
                let k = K::Id(rng.random() as u32 % most);
                let v = (V::Int(n), V::Str(text.clone()));
                match rng.random() % 12 {
                    0..=5 => {
                        a.insert(k.clone(), v.clone());
                        b.insert(k, v);
                    }
                    6 | 7 => {
                        let i = a.find(&k);
                        assert_eq!(i, b.get_index_of(&k));
                        if let Some(i) = i {
                            assert_eq!(format!("{:?}", a.remove(i)), format!("{:?}", b.shift_remove_index(i).unwrap().1));
                        }
                    }
                    8 if !b.is_empty() => {
                        let i = rng.random() as usize % b.len();
                        a.refile(i, k.clone());
                        let _ = b.replace_index(i, k);
                    }
                    9 => a.trim(),
                    10 if n % 5 == 0 => {
                        let mut i = 0;
                        a.retain(|| { i += 1; i % 3 > 0 });
                        i = 0;
                        b.retain(|_, _| { i += 1; i % 3 > 0 });
                    }
                    11 if n % 100 == 0 => (a.clear(), b.clear()).0,
                    _ => a = a.clone(),
                }
                assert_eq!((a.len(), format!("{a:?}")), (b.len(), format!("{b:?}")));
                let k = K::Id(rng.random() as u32 % most);
                assert_eq!(format!("{:?}", a.get(&k)), format!("{:?}", b.get(&k)));
                assert_eq!(format!("{:?} {:?}", a.first(), a.last()), format!("{:?} {:?}", b.first().map(|x| x.1), b.last().map(|x| x.1)));
            }
        }
        assert_eq!(Arc::strong_count(&text), 1);
    }
}
