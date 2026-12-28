//! Squarified treemap layout.
use crate::scan::{Node, NodePath};
use eframe::egui::{pos2, vec2, Rect};

pub struct Cell {
    pub rect: Rect,
    pub path: NodePath,
    pub is_dir: bool,
    /// Folder with a title strip.
    pub titled: bool,
}

pub const TITLE: f32 = 20.0;
const MIN_AREA: f32 = 14.0;

/// Cells in drawing order: a folder comes before what is inside it.
pub fn layout(node: &Node, path: &NodePath, rect: Rect) -> Vec<Cell> {
    let mut out = Vec::new();
    fill(node, &mut path.clone(), rect, &mut out);
    out
}

fn fill(node: &Node, path: &mut NodePath, rect: Rect, out: &mut Vec<Cell>) {
    let sizes = node.children.iter().map(|c| c.size);
    for (i, r) in squarify(sizes, node.size, rect).into_iter().enumerate() {
        let child = &node.children[i];
        path.push(i);
        let titled = child.is_dir && r.width() > 56.0 && r.height() > TITLE + 14.0;
        out.push(Cell { rect: r, path: path.clone(), is_dir: child.is_dir, titled });
        if child.is_dir {
            let mut inner = r.shrink(if r.width().min(r.height()) > 12.0 { 2.0 } else { 0.5 });
            if titled {
                inner.min.y += TITLE - 2.0;
            }
            if inner.width() > 3.0 && inner.height() > 3.0 {
                fill(child, path, inner, out);
            }
        }
        path.pop();
    }
}

/// Rectangles for the leading `sizes` (largest first) that are big enough to see.
fn squarify(sizes: impl Iterator<Item = u64>, total: u64, mut rect: Rect) -> Vec<Rect> {
    if total == 0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Vec::new();
    }
    let scale = rect.area() as f64 / total as f64;
    let areas: Vec<f32> =
        sizes.map(|s| (s as f64 * scale) as f32).take_while(|&a| a >= MIN_AREA).collect();
    let mut out = Vec::with_capacity(areas.len());
    let mut start = 0;
    while start < areas.len() {
        let side = rect.width().min(rect.height());
        if side <= 0.0 {
            break;
        }
        // Grow the row while its worst aspect ratio keeps improving.
        let worst = |sum: f32, min: f32| {
            let s2 = side * side;
            (s2 * areas[start] / (sum * sum)).max(sum * sum / (s2 * min))
        };
        let mut sum = areas[start];
        let mut end = start + 1;
        while end < areas.len()
            && worst(sum + areas[end], areas[end]) <= worst(sum, areas[end - 1])
        {
            sum += areas[end];
            end += 1;
        }
        let thick = sum / side;
        let mut at = 0.0;
        for &area in &areas[start..end] {
            let len = area / thick;
            out.push(if rect.width() >= rect.height() {
                Rect::from_min_size(pos2(rect.left(), rect.top() + at), vec2(thick, len))
            } else {
                Rect::from_min_size(pos2(rect.left() + at, rect.top()), vec2(len, thick))
            });
            at += len;
        }
        if rect.width() >= rect.height() {
            rect.min.x += thick;
        } else {
            rect.min.y += thick;
        }
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_match_sizes_without_overlap() {
        let sizes = [600u64, 600, 400, 300, 200, 200, 100];
        let bounds = Rect::from_min_size(pos2(10.0, 20.0), vec2(600.0, 400.0));
        let rects = squarify(sizes.iter().copied(), 2400, bounds);
        assert_eq!(rects.len(), sizes.len());
        for (i, r) in rects.iter().enumerate() {
            assert!((r.area() - sizes[i] as f32 * 100.0).abs() < 20.0);
            assert!(bounds.expand(0.1).contains_rect(*r));
            for other in &rects[i + 1..] {
                let o = r.intersect(*other);
                assert!(o.width() <= 0.01 || o.height() <= 0.01);
            }
        }
    }

    #[test]
    fn empty_and_tiny_are_dropped() {
        let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        assert!(squarify([0, 0].into_iter(), 0, bounds).is_empty());
        assert_eq!(squarify([1_000_000, 1].into_iter(), 1_000_001, bounds).len(), 1);
    }
}
