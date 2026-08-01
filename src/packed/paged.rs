use super::vector::PackedIntVec;

use super::traits::*;

#[derive(Debug, Clone)]
// pub struct PagedIntVec<Codec = XorCodec> {
pub struct PagedIntVec<Codec = DiffCodec> {
    // pub struct PagedIntVec<Codec = IdentityCodec> {
    pub page_size: usize,
    pub num_entries: usize,
    pub anchors: PackedIntVec,
    pub pages: Vec<PackedIntVec>,
    initial_width: usize,
    codec: Codec,
}

/// Abstraction of the method used by a [`PagedIntVec`] to pack
/// elements into a page, to reduce memory consumption.
pub trait PagedCodec {
    fn encode(value: u64, anchor: u64) -> u64;

    fn decode(value: u64, anchor: u64) -> u64;
}

#[derive(Debug, Clone, Default)]
pub struct XorCodec();

impl PagedCodec for XorCodec {
    #[inline]
    fn encode(value: u64, anchor: u64) -> u64 {
        if value == 0 {
            0
        } else {
            ((value ^ anchor) << 1) + 1
        }
    }

    #[inline]
    fn decode(diff: u64, anchor: u64) -> u64 {
        if diff == 0 {
            0
        } else {
            (diff >> 1) ^ anchor
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiffCodec();

impl PagedCodec for DiffCodec {
    #[inline]
    fn encode(value: u64, anchor: u64) -> u64 {
        if value == 0 {
            0
        } else if value >= anchor {
            let raw_diff = value - anchor;
            raw_diff + raw_diff / 4 + 1
        } else {
            5 * (anchor - value)
        }
    }

    #[inline]
    fn decode(diff: u64, anchor: u64) -> u64 {
        if diff == 0 {
            0
        } else if diff % 5 == 0 {
            anchor - diff / 5
        } else {
            anchor + diff - diff / 5 - 1
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct IdentityCodec();

impl PagedCodec for IdentityCodec {
    #[inline]
    fn encode(value: u64, _anchor: u64) -> u64 {
        value
    }

    #[inline]
    fn decode(value: u64, _anchor: u64) -> u64 {
        value
    }
}

crate::impl_space_usage!(PagedIntVec, [anchors, pages]);

impl Default for PagedIntVec {
    fn default() -> Self {
        Self::new(64)
    }
}

impl PagedIntVec {
    pub fn new(page_size: usize) -> Self {
        let num_entries = 0;
        let pages = Vec::new();
        let anchors = Default::default();
        let initial_width = 1;
        PagedIntVec {
            page_size,
            num_entries,
            anchors,
            pages,
            initial_width,
            codec: Default::default(),
        }
    }

    pub fn new_with_width(page_size: usize, initial_width: usize) -> Self {
        let num_entries = 0;
        let pages = Vec::new();
        let anchors = Default::default();
        PagedIntVec {
            page_size,
            num_entries,
            anchors,
            pages,
            initial_width,
            codec: Default::default(),
        }
    }

    pub fn resize_with_width(&mut self, new_size: usize, width: usize) {
        #[allow(clippy::comparison_chain)]
        if new_size < self.num_entries {
            let num_pages = if new_size == 0 {
                0
            } else {
                (new_size - 1) / self.page_size + 1
            };

            self.anchors.resize(num_pages);
            self.pages
                .resize_with(num_pages, || PackedIntVec::new_with_width(width));
        } else if new_size > self.num_entries {
            self.reserve(new_size);
        }

        self.num_entries = new_size;
    }

    pub fn resize(&mut self, new_size: usize) {
        #[allow(clippy::comparison_chain)]
        if new_size < self.num_entries {
            let num_pages = if new_size == 0 {
                0
            } else {
                (new_size - 1) / self.page_size + 1
            };

            self.anchors.resize(num_pages);
            self.pages.resize_with(num_pages, Default::default);
        } else if new_size > self.num_entries {
            self.reserve(new_size);
        }

        self.num_entries = new_size;
    }

    pub fn reserve(&mut self, new_size: usize) {
        if new_size > self.pages.len() * self.page_size {
            let num_pages = (new_size - 1) / self.page_size + 1;

            self.anchors.reserve(num_pages);
            self.pages.reserve(num_pages - self.pages.len());

            self.anchors.resize(num_pages);
            while num_pages > self.pages.len() {
                let mut new_page = PackedIntVec::new();
                new_page.resize(self.page_size);
                self.pages.push(new_page);
            }
        }
    }

    #[inline]
    pub(super) fn page_width(&self) -> usize {
        self.page_size
    }

    #[inline]
    pub fn page_size(&self) -> usize {
        self.page_size
    }

    pub fn save_diagnostics<W: std::io::Write>(
        &self,
        mut w: W,
    ) -> std::io::Result<()> {
        writeln!(&mut w, "# Elements {:6}", self.num_entries)?;
        writeln!(&mut w, "# Pages    {:6}", self.pages.len())?;

        writeln!(
            &mut w,
            "{:<7},{:<5},{:<6},{:<6},{:<6}",
            "PageIx", "Width", "Min", "Median", "Max"
        )?;

        for (page_ix, page) in self.pages.iter().enumerate() {
            let mut min = std::u64::MAX;
            let mut max = 0u64;
            let mut median = 0u64;

            for (i, v) in page.iter().enumerate() {
                min = min.min(v);
                max = max.max(v);
                if i == page.len() / 2 {
                    median = v;
                }
            }

            writeln!(
                &mut w,
                "{:<7},{:<5},{:<6},{:<6},{:<6}",
                page_ix,
                page.width(),
                min,
                median,
                max
            )?;
        }

        Ok(())
    }

    pub fn print_diagnostics(&self) {
        println!(
            "Elements {:6}\tPage size {:4}\tPages {:6}",
            self.num_entries,
            self.page_size,
            self.pages.len()
        );
        println!(
            "{:>7}\t{:>5}\t{:>6}\t{:>6}",
            "Page Ix", "Width", "Min", "Max"
        );
        for (page_ix, page) in self.pages.iter().enumerate() {
            let mut min = std::u64::MAX;
            let mut max = 0u64;

            for v in page.iter() {
                min = min.min(v);
                max = max.max(v);
            }

            println!(
                "{:>7}\t{:>5}\t{:>6}\t{:>6}",
                page_ix,
                page.width(),
                min,
                max
            );
        }
    }
}

impl<T: PagedCodec> PagedIntVec<T> {
    #[inline]
    pub fn pages_full(&self) -> bool {
        self.num_entries == self.pages.len() * self.page_size
    }

    /// Fills the last page in this [`PagedIntVec`] using the provided
    /// slice, without adding a new page. Returns `None` if the `self`
    /// is empty, the last page is full, or if `data` is empty.
    /// Otherwise, returns the remainder of the slice that wasn't
    /// added to the page.
    #[inline]
    fn fill_last_page<'a>(
        &mut self,
        buf: &mut Vec<u64>,
        data: &'a [u64],
    ) -> Option<&'a [u64]> {
        if data.is_empty() || self.anchors.is_empty() {
            return None;
        }

        let last_page_slots =
            self.page_size - (self.num_entries % self.page_size);

        let split_index = last_page_slots.min(data.len());

        let (page, rest) = data.split_at(split_index);

        // get and set address the page holding an element as
        // index / page_size, so the page being filled has to be found
        // the same way. Using pages.len() - 1 instead agrees only
        // while num_entries and pages.len() stay in step, which
        // reserve() breaks.
        let last_page_ix = self.num_entries / self.page_size;

        let mut anchor = self.anchors.get(last_page_ix);

        if anchor == 0 {
            anchor =
                page.iter().copied().filter(|&x| x != 0).min().unwrap_or(0);

            self.anchors.set(last_page_ix, anchor);
        }

        buf.clear();
        if buf.capacity() < page.len() {
            buf.reserve(page.len() - buf.capacity());
        }

        buf.extend(page.iter().copied().map(|v| T::encode(v, anchor)));

        let width = buf.iter().copied().max().map(super::width_for)?;

        let last_page = self.pages.get_mut(last_page_ix)?;

        // the pages must all have page_size entries on the
        // PackedIntVec, so to use append_iter to fill the remainder
        // of the last page, we have to set its element count
        // accordingly
        last_page.resize(self.num_entries % self.page_size);
        last_page.append_iter(width, buf.iter().copied());
        last_page.resize(self.page_size);

        self.num_entries += page.len();

        Some(rest)
    }

    /// Append a new page containing the values in `data`. Returns the
    /// subslice of elements that didn't fit in the page size, or
    /// `None` if the last page in the vector was not full, or `data`
    /// was empty.
    #[inline]
    fn append_page<'a>(
        &mut self,
        buf: &mut Vec<u64>,
        data: &'a [u64],
    ) -> Option<&'a [u64]> {
        if data.is_empty() {
            return None;
        }

        let split_index = self.page_size.min(data.len());

        let (page, rest) = data.split_at(split_index);

        let anchor =
            page.iter().copied().filter(|&x| x != 0).min().unwrap_or(0);

        buf.clear();
        if buf.capacity() < page.len() {
            buf.reserve(page.len() - buf.capacity());
        }

        buf.extend(page.iter().copied().map(|v| T::encode(v, anchor)));

        let width = buf.iter().copied().max().map(super::width_for)?;
        let width = width.max(1);

        let mut new_page =
            PackedIntVec::with_width_and_capacity(width, self.page_size);

        new_page.append_iter(width, buf.iter().copied());
        new_page.resize(self.page_size);

        self.anchors.append(anchor);
        self.pages.push(new_page);

        self.num_entries += page.len();

        Some(rest)
    }

    #[inline]
    /// Bulk append.
    ///
    /// This path always pushes whole new pages, so it requires that
    /// the pages currently hold exactly the entries counted by
    /// `num_entries`. `reserve` breaks that: it pushes empty pages
    /// without raising `num_entries`, and the appended data would then
    /// land past them while `get` kept reading the reserved ones. That
    /// combination has no callers, and this asserts rather than
    /// silently losing every value.
    pub fn append_pages(&mut self, buf: &mut Vec<u64>, mut data: &[u64]) {
        if data.is_empty() {
            return;
        }

        assert!(
            self.pages.len()
                == (self.num_entries + self.page_size - 1) / self.page_size,
            "append_pages needs {} pages for {} entries, found {}: \
             reserve() and bulk append do not compose",
            (self.num_entries + self.page_size - 1) / self.page_size,
            self.num_entries,
            self.pages.len()
        );

        if !self.pages_full() {
            data = self.fill_last_page(buf, data).unwrap();
        }

        while !data.is_empty() {
            if let Some(rest) = self.append_page(buf, data) {
                data = rest;
            } else {
                break;
            }
        }
    }
}

/// Sequential reader over a `PagedIntVec`.
///
/// `get` recomputes the page index, loads the page's anchor and
/// bounds-checks on every element. Walking a whole path that way is
/// three lookups per step, and a pangenome has hundreds of millions of
/// them. This hoists the page and the anchor and only refreshes them
/// when the walk crosses a page boundary.
pub struct PagedIter<'a, T: PagedCodec> {
    vec: &'a PagedIntVec<T>,
    ix: usize,
    end: usize,
    page: Option<&'a PackedIntVec>,
    anchor: u64,
}

impl<'a, T: PagedCodec> Iterator for PagedIter<'a, T> {
    type Item = u64;

    #[inline]
    fn next(&mut self) -> Option<u64> {
        if self.ix >= self.end {
            return None;
        }

        let offset = self.ix % self.vec.page_size;

        if offset == 0 || self.page.is_none() {
            let page_ix = self.ix / self.vec.page_size;
            self.page = self.vec.pages.get(page_ix);
            self.anchor = self.vec.anchors.get(page_ix);
        }

        let page = self.page?;
        let value = T::decode(page.get(offset), self.anchor);

        self.ix += 1;

        Some(value)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end.saturating_sub(self.ix);
        (n, Some(n))
    }
}

impl<T: PagedCodec> PagedIntVec<T> {
    /// Read `start..end` in order, hoisting the page and anchor.
    ///
    /// The range is clamped to the entries this vector actually owns:
    /// every page's inner `PackedIntVec` is resized to `page_size` even
    /// when only part of the last one is used, so reading past
    /// `num_entries` would return decoded padding as if it were data.
    pub fn iter_range(&self, start: usize, end: usize) -> PagedIter<'_, T> {
        let end = end.min(self.num_entries);
        let start = start.min(end);

        PagedIter {
            vec: self,
            ix: start,
            end,
            page: None,
            anchor: 0,
        }
    }
}

impl<T: PagedCodec> PackedCollection for PagedIntVec<T> {
    #[inline]
    fn len(&self) -> usize {
        self.num_entries
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    fn clear(&mut self) {
        self.pages.clear();
        self.anchors.clear();
        self.num_entries = 0;
    }

    #[inline]
    fn set(&mut self, index: usize, value: u64) {
        assert!(index < self.num_entries);

        let page_ix = index / self.page_size;
        let mut anchor = self.anchors.get(page_ix);

        if anchor == 0 {
            self.anchors.set(page_ix, value);
            anchor = value;
        }

        self.pages[page_ix]
            .set(index % self.page_size, T::encode(value, anchor));
    }

    #[inline]
    fn get(&self, index: usize) -> u64 {
        assert!(index < self.num_entries);
        let page_ix = index / self.page_size;
        T::decode(
            self.pages[page_ix].get(index % self.page_size),
            self.anchors.get(page_ix),
        )
    }

    #[inline]
    fn append(&mut self, value: u64) {
        if self.num_entries == self.pages.len() * self.page_size {
            let mut new_page = PackedIntVec::new_with_width(self.initial_width);
            new_page.resize(self.page_size);
            self.anchors.append(0);
            self.pages.push(new_page);
        }

        self.num_entries += 1;
        if value != 0 {
            self.set(self.num_entries - 1, value);
        }
    }

    #[inline]
    fn pop(&mut self) {
        if self.num_entries > 0 {
            self.num_entries -= 1;

            while self.num_entries + self.page_size
                <= self.pages.len() * self.page_size
            {
                self.pages.pop();
                self.pages.shrink_to_fit();
                self.anchors.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use quickcheck::{quickcheck, Arbitrary, Gen};

    impl Arbitrary for PagedIntVec {
        fn arbitrary<G: Gen>(g: &mut G) -> PagedIntVec {
            let mut paged = PagedIntVec::new(64);
            let u64_vec: Vec<u64> = Vec::arbitrary(g);

            for v in u64_vec {
                paged.append(v);
            }
            paged
        }
    }

    #[test]
    fn append_slice() {
        // 25 values
        let values = vec![
            2464, 5400, 1398, 1335, 81, 7006, 9025, 9167, 2235, 5376, 3198,
            7302, 1273, 3716, 363, 8808, 4834, 9841, 9999, 5661, 9424, 4530,
            7128, 945, 4138,
        ];

        let mut paged = PagedIntVec::new(10);

        let mut buf: Vec<u64> = Vec::with_capacity(10);

        let rest = paged.append_page(&mut buf, &values);
        println!("paged len: {}", paged.len());
        println!("num pages: {}", paged.pages.len());
        println!("rest:  {:?}", rest);

        // for i in 1..=paged.len() {
        for i in 0..paged.len() {
            let val = paged.get(i);
            println!("  {:2} - {}", i, val);
        }

        println!("----------------------");

        let values_2 = [842, 381, 7128, 6778];

        let rest_2 = paged.append_page(&mut buf, &values_2);
        println!("paged len: {}", paged.len());
        println!("num pages: {}", paged.pages.len());
        println!("rest_2:  {:?}", rest_2);

        for i in 0..paged.len() {
            let val = paged.get(i);
            println!("  {:2} - {}", i, val);
        }

        println!("----------------------");
        let rest_3 = paged.fill_last_page(&mut buf, rest.unwrap());

        println!("paged len: {}", paged.len());
        println!("num pages: {}", paged.pages.len());
        println!("rest_3:  {:?}", rest_3);

        for i in 0..paged.len() {
            let val = paged.get(i);
            println!("  {:2} - {}", i, val);
        }
    }

    // quickcheck! {
    //     fn append_slice(values: Vec<u64>) -> bool {

    //     }
    // }

    quickcheck! {
        fn prop_paged_append(paged: PagedIntVec, value: u64) -> bool {
            let mut paged = paged;

            let entries_before = paged.len();

            paged.append(value);

            let entries_correct = paged.len() == entries_before + 1;
            let last_val_correct = paged.get(paged.len() - 1) == value;

            entries_correct && last_val_correct
        }
    }

    quickcheck! {
        fn prop_paged_set(paged: PagedIntVec, ix: usize, value: u64) -> bool {
            let mut paged = paged;
            if paged.len() == 0 {
                return true;
            }
            let ix = ix % paged.len();

            let len_before = paged.len();
            let pages_before = paged.pages.len();
            paged.set(ix, value);

            let set_correct = paged.get(ix) == value;
            let len_correct = paged.len() == len_before;
            let pages_correct = paged.pages.len() == pages_before;

            set_correct && len_correct && pages_correct
        }
    }

    quickcheck! {
        fn prop_paged_pop(paged: PagedIntVec) -> bool {
            let mut paged = paged;

            let len_before = paged.len();

            paged.pop();

            let len_correct = if len_before == 0 {
                paged.len() == 0
            } else {
                paged.len() == len_before - 1
            };

            len_correct
        }
    }
}

#[cfg(test)]
mod fill_last_page_tests {
    use super::*;
    use crate::packed::traits::*;

    /// reserve() grows pages without growing num_entries, so the page
    /// holding the next element stops being the last page in the Vec.
    /// fill_last_page addressed it as pages.len() - 1 while get and set
    /// use index / page_size, which silently wrote the anchor and the
    /// data into a different page.
    #[test]
    fn append_pages_with_no_reserve_round_trips() {
        let page_size = 16;

        let mut v = PagedIntVec::new(page_size);
        let mut buf: Vec<u64> = Vec::new();

        let values: Vec<u64> = (0..50u64).map(|i| (i * 7) + 3).collect();

        v.append_pages(&mut buf, &values);

        assert_eq!(v.len(), values.len());

        for (i, &want) in values.iter().enumerate() {
            assert_eq!(v.get(i), want, "index {}", i);
        }
    }

    /// reserve() leaves pages the bulk append would write past, which
    /// used to lose every appended value silently
    #[test]
    #[should_panic(expected = "do not compose")]
    fn append_pages_after_reserve_is_rejected() {
        let mut v = PagedIntVec::new(16);
        let mut buf: Vec<u64> = Vec::new();

        v.reserve(17);
        v.append_pages(&mut buf, &[1, 2, 3]);
    }

    #[test]
    fn append_pages_in_several_calls_round_trips() {
        let page_size = 16;

        let mut v = PagedIntVec::new(page_size);
        let mut buf: Vec<u64> = Vec::new();

        let mut all: Vec<u64> = Vec::new();

        for chunk in 0..7u64 {
            let values: Vec<u64> =
                (0..13u64).map(|i| (chunk * 100) + i + 1).collect();

            v.append_pages(&mut buf, &values);
            all.extend(values);
        }

        assert_eq!(v.len(), all.len());

        for (i, &want) in all.iter().enumerate() {
            assert_eq!(v.get(i), want, "index {}", i);
        }
    }
}
