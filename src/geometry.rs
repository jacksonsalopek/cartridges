//! Logical pixels. No separate scrollbar gutter, including at fractional scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub gap: f32,
    pub inset: f32,
}
impl Grid {
    pub fn fit(width: f32) -> Self {
        let columns = (((width - 28.) / 166.).floor() as usize).max(1);
        let spare = width - 150. * columns as f32;
        let gap = if columns == 1 {
            0.
        } else {
            ((spare - 44.) / (columns - 1) as f32).min(20.)
        };
        let inset = (spare - gap * (columns - 1) as f32) / 2.;
        Self {
            columns,
            gap,
            inset,
        }
    }
}
pub fn reconcile(ids: &[String], previous: Option<&String>, index: usize) -> Option<String> {
    previous
        .filter(|id| ids.contains(id))
        .or_else(|| ids.get(index))
        .or(ids.last())
        .cloned()
}
#[test]
fn ui_01_fits_and_centers() {
    for (w, c, g, x) in [
        (1024., 6, 16., 22.),
        (1216., 7, 20., 23.),
        (1024., 6, 16., 22.),
    ] {
        assert_eq!(
            Grid::fit(w),
            Grid {
                columns: c,
                gap: g,
                inset: x
            }
        );
    }
    for w in 194..8192 {
        let Grid {
            columns: c,
            gap: g,
            inset: x,
        } = Grid::fit(w as f32);
        assert!(x >= 21.999 && g <= 20.);
        assert!((2. * x + c as f32 * 150. + (c - 1) as f32 * g - w as f32).abs() < 0.001);
    }
}
#[test]
fn ui_03_selection() {
    let ids = ["a".to_string(), "c".to_string()];
    assert_eq!(reconcile(&ids, Some(&"b".into()), 1), Some("c".into()));
    assert_eq!(reconcile(&ids, None, 2), Some("c".into()));
    assert_eq!(reconcile(&ids, Some(&"a".into()), 1), Some("a".into()));
    assert_eq!(reconcile(&[], Some(&"a".into()), 1), None);
}
