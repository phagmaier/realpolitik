use std::ops::{Index, IndexMut};

use sim::{Hex, MapSize};

#[derive(Clone)]
pub(crate) struct Grid<T> {
    size: MapSize,
    cells: Vec<T>,
}

pub(crate) fn everywhere(size: MapSize) -> impl Iterator<Item = Hex> {
    (0..size.columns.get())
        .flat_map(move |column| (0..size.rows.get()).map(move |row| Hex { column, row }))
}

pub(crate) fn from_edge(size: MapSize, at: Hex) -> u16 {
    let across = at.column.min(size.columns.get() - 1 - at.column);
    across.min(at.row).min(size.rows.get() - 1 - at.row)
}

impl<T> Grid<T> {
    pub(crate) fn new(size: MapSize, value: impl FnMut(Hex) -> T) -> Self {
        Self {
            size,
            cells: everywhere(size).map(value).collect(),
        }
    }

    fn place(&self, at: Hex) -> usize {
        usize::from(at.column) * usize::from(self.size.rows.get()) + usize::from(at.row)
    }
}

impl<T> Index<Hex> for Grid<T> {
    type Output = T;

    fn index(&self, at: Hex) -> &T {
        &self.cells[self.place(at)]
    }
}

impl<T> IndexMut<Hex> for Grid<T> {
    fn index_mut(&mut self, at: Hex) -> &mut T {
        let place = self.place(at);
        &mut self.cells[place]
    }
}

pub(crate) fn regions(size: MapSize, belongs: impl Fn(Hex) -> bool) -> Vec<Vec<Hex>> {
    let mut reached = Grid::new(size, |_| false);
    let mut regions = Vec::new();
    for first in everywhere(size).filter(|&at| belongs(at)) {
        if reached[first] {
            continue;
        }
        reached[first] = true;
        let mut region = vec![first];
        let mut next = 0;
        while let Some(&at) = region.get(next) {
            next += 1;
            for beside in size.neighbors(at) {
                if belongs(beside) && !reached[beside] {
                    reached[beside] = true;
                    region.push(beside);
                }
            }
        }
        regions.push(region);
    }
    regions
}

pub(crate) fn highest(
    hexes: impl Iterator<Item = Hex>,
    count: usize,
    score: impl Fn(Hex) -> i64,
) -> Vec<Hex> {
    let mut hexes: Vec<_> = hexes.collect();
    hexes.sort_by_cached_key(|&at| (-score(at), at));
    hexes.truncate(count);
    hexes
}
