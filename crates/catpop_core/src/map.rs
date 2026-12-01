//! Grid map: which cells are path, which are buildable, and the ordered
//! route bloons follow from entrance to exit.
//!
//! Maps are written as ASCII so they're easy to edit by hand:
//!   `.` grass (cats can be placed)
//!   `#` path
//!   `S` entrance (a path cell on the map edge)
//!   `E` exit     (a path cell on the map edge)
//!   `X` blocked  (scenery: no path, no cats)

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Grass,
    Path,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GridPos {
    pub x: i32,
    pub y: i32,
}

impl GridPos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MapError {
    Empty,
    RaggedRows { row: usize },
    UnknownChar { ch: char, x: usize, y: usize },
    MissingEntrance,
    MissingExit,
    /// The path forks or dead-ends at this cell, so the route is ambiguous.
    BadPathAt(GridPos),
    /// Some path cells aren't on the entrance→exit route.
    UnreachablePathCells(usize),
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for MapError {}

#[derive(Debug, Clone)]
pub struct Map {
    pub width: i32,
    pub height: i32,
    cells: Vec<Cell>,
    /// Ordered path cells, entrance first, exit last.
    pub route: Vec<GridPos>,
}

impl Map {
    pub fn from_ascii(src: &str) -> Result<Self, MapError> {
        let rows: Vec<&str> = src
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("# "))
            .collect();
        if rows.is_empty() {
            return Err(MapError::Empty);
        }
        let width = rows[0].chars().count();
        let height = rows.len();
        let mut cells = Vec::with_capacity(width * height);
        let (mut start, mut exit) = (None, None);

        for (y, row) in rows.iter().enumerate() {
            if row.chars().count() != width {
                return Err(MapError::RaggedRows { row: y });
            }
            for (x, ch) in row.chars().enumerate() {
                let pos = GridPos::new(x as i32, y as i32);
                cells.push(match ch {
                    '.' => Cell::Grass,
                    '#' => Cell::Path,
                    'X' => Cell::Blocked,
                    'S' => {
                        start = Some(pos);
                        Cell::Path
                    }
                    'E' => {
                        exit = Some(pos);
                        Cell::Path
                    }
                    _ => return Err(MapError::UnknownChar { ch, x, y }),
                });
            }
        }

        let mut map = Map {
            width: width as i32,
            height: height as i32,
            cells,
            route: Vec::new(),
        };
        let start = start.ok_or(MapError::MissingEntrance)?;
        let exit = exit.ok_or(MapError::MissingExit)?;
        map.route = map.trace_route(start, exit)?;
        Ok(map)
    }

    pub fn cell(&self, p: GridPos) -> Option<Cell> {
        if p.x < 0 || p.y < 0 || p.x >= self.width || p.y >= self.height {
            return None;
        }
        Some(self.cells[(p.y * self.width + p.x) as usize])
    }

    /// Can a cat be placed here (ignoring other cats)?
    pub fn is_buildable(&self, p: GridPos) -> bool {
        self.cell(p) == Some(Cell::Grass)
    }

    /// Walk the path from entrance to exit. Each path cell must have exactly
    /// one unvisited path neighbour, so the route is unambiguous.
    fn trace_route(&self, start: GridPos, exit: GridPos) -> Result<Vec<GridPos>, MapError> {
        const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let mut route = vec![start];
        let mut prev: Option<GridPos> = None;
        let mut cur = start;

        while cur != exit {
            let next: Vec<GridPos> = DIRS
                .iter()
                .map(|(dx, dy)| GridPos::new(cur.x + dx, cur.y + dy))
                .filter(|&n| Some(n) != prev && self.cell(n) == Some(Cell::Path))
                .collect();
            if next.len() != 1 {
                return Err(MapError::BadPathAt(cur));
            }
            prev = Some(cur);
            cur = next[0];
            route.push(cur);
        }

        let total = self.cells.iter().filter(|c| **c == Cell::Path).count();
        if total != route.len() {
            return Err(MapError::UnreachablePathCells(total - route.len()));
        }
        Ok(route)
    }
}
