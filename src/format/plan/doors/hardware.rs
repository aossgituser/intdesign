//! Door hardware is independent of the panel symbol. Keep the geometry in
//! the leaf's vertex range so that hardware moves with the panel.
use super::*;

#[derive(Clone, Copy, Default)]
struct Face<'a> {
    code: Option<usize>,
    spec: Option<Data<'a>>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Handles<'a> {
    faces: [Face<'a>; 2],
    setback: Option<f32>,
    height: Option<f32>,
}

impl<'a> Handles<'a> {
    pub(super) fn read(data: Data<'a>) -> Option<Self> {
        if u(data, 0) != 7 {
            return None;
        }
        let mut faces = [Face::default(); 2];
        let mut tail = data.get(46..)?;
        for i in 0..7 {
            if u(data, 4 + i * 6) != i {
                return None;
            }
            let (&flag, rest) = tail.split_first()?;
            tail = rest;
            let spec = match flag {
                0 => None,
                1 if tail.get(..4)? == b"\xcd\xab\x72\0" => {
                    let size = u(tail, 4);
                    if size < 8 {
                        return None;
                    }
                    let (desc, rest) = tail.get(4..)?.split_at_checked(size)?;
                    tail = rest;
                    Some(desc)
                }
                _ => return None,
            };
            if let Some(face) = faces.get_mut(i) {
                let code =
                    u16::from_le_bytes(data[8 + i * 6..10 + i * 6].try_into().ok()?) as usize;
                face.code = (code != DEFAULT_STYLE).then_some(code);
                face.spec = spec;
            }
        }
        let dims = tail.get(..4)?;
        let inches = |i| u16::from_le_bytes([dims[i], dims[i + 1]]) as f32 / 16.;
        let setback = inches(0);
        let height = inches(2);
        Some(Self {
            faces,
            setback: (1.0..=6.).contains(&setback).then_some(setback),
            height: (12.0..=72.).contains(&height).then_some(height),
        })
    }

    pub(super) fn inherit(&mut self, base: Self) {
        self.setback = self.setback.or(base.setback);
        self.height = self.height.or(base.height);
        for (face, default) in self.faces.iter_mut().zip(base.faces) {
            if face.code.is_none() {
                face.code = default.code;
                face.spec = face.spec.or(default.spec);
            }
        }
    }
}

pub(super) struct Mount<'s, 'a> {
    pub axis: Line,
    pub low: f32,
    pub end: bool,
    pub style: &'s Style<'a>,
}

impl Mount<'_, '_> {
    // Preserve the exact original counts and bounds for .pvproj fingerprints.
    // The old proxy is also available if the floor exhausts its geometry budget.
    pub(super) fn baseline(&self, batch: &mut Batch) {
        let Self {
            axis,
            low,
            end,
            style,
        } = *self;
        let w = axis.len;
        let x = if end { w - 2.5 } else { 2.5 };
        let z = low + 36.;
        let pull = matches!(style.operation, 3 | 4 | 9 | 10);
        for side in [-1., 1.] {
            let handle = Line {
                origin: axis.at(x, side * (style.depth * 0.5 + 0.75)),
                ..axis
            };
            let span = if pull {
                [-0.45, 0.45]
            } else if end {
                [-4., 0.5]
            } else {
                [-0.5, 4.]
            };
            let radius = if pull { 4. } else { 0.4 };
            batch.solid(handle, 1.6, span, [z - radius; 2], [z + radius; 2]);
        }
    }

    pub(super) fn draw(&self, batch: &mut Batch, lib: &symbols::Library, height: f32) {
        let Self {
            axis,
            low,
            end,
            style,
        } = *self;
        let handles = style.handles;
        let setback = handles.setback.unwrap_or(2.5);
        let x = if end { axis.len - setback } else { setback };
        let z = low + handles.height.filter(|&h| h < height - 3.).unwrap_or(36.);
        let finish = lib.hardware_color(style.hardware);
        let pull = matches!(style.operation, 3 | 4 | 9 | 10);
        for (i, face) in handles.faces.iter().enumerate() {
            let side = if i == 0 { -1. } else { 1. };
            // Library symbols project along local -Y. Rotate about Z for the
            // opposite face, preserving winding and the escutcheon's top.
            let place = |p: Vec3| {
                world(
                    axis.at(x - side * p.x, side * (style.depth * 0.5 - p.y)),
                    z + p.z,
                )
            };
            if face
                .spec
                .is_some_and(|spec| lib.handle(spec, batch, finish, place).is_some())
            {
                continue;
            }
            let other = handles.faces[1 - i];
            if face.code == Some(0) && (other.spec.is_some() || other.code.is_some_and(|c| c != 0))
            {
                continue;
            }
            let direction = if end { side } else { -side };
            let mut turn = |profile: &[(f32, f32)], map: &dyn Fn(Vec3) -> Vec3| {
                turned(batch, profile, |p| place(map(p)));
            };
            if pull && face.code == Some(0) {
                // Low-profile finger cup for a bypass leaf.
                turn(
                    &[
                        (0., 1.1),
                        (0.12, 1.1),
                        (0.16, 1.),
                        (0.16, 0.83),
                        (0.04, 0.72),
                        (0.04, 0.),
                    ],
                    &|p| p,
                );
            } else if pull {
                for offset in [-3.5, 3.5] {
                    turn(&[(0., 0.48), (0.15, 0.48), (0.2, 0.3), (1.6, 0.3)], &|p| {
                        p + vec3(0., 0., offset)
                    });
                }
                turn(
                    &[
                        (-4., 0.),
                        (-4., 0.3),
                        (-3.92, 0.38),
                        (3.92, 0.38),
                        (4., 0.3),
                        (4., 0.),
                    ],
                    &|p| vec3(p.x, p.z - 1.6, -p.y),
                );
            } else if face.code == Some(3) {
                turn(
                    &[
                        (0., 1.3),
                        (0.2, 1.3),
                        (0.28, 1.2),
                        (0.28, 0.48),
                        (0.42, 0.4),
                        (2.15, 0.4),
                        (2.3, 0.3),
                        (2.3, 0.),
                    ],
                    &|p| p,
                );
                turn(
                    &[(0., 0.32), (1., 0.28), (3.85, 0.35), (4., 0.25), (4., 0.)],
                    &|p| vec3(-direction * p.y, direction * p.x - 1.96, p.z),
                );
            } else {
                turn(
                    &[
                        (0., 1.32),
                        (0.14, 1.32),
                        (0.23, 1.24),
                        (0.29, 0.64),
                        (0.45, 0.48),
                        (1.02, 0.39),
                        (1.17, 0.65),
                        (1.41, 0.91),
                        (1.7, 1.05),
                        (2., 1.08),
                        (2.32, 0.99),
                        (2.55, 0.78),
                        (2.7, 0.44),
                        (2.75, 0.),
                    ],
                    &|p| p,
                );
            }
            batch.1.resize(batch.0.len(), finish);
        }
    }
}

// Revolve (distance out from the panel, radius) in inches. Close caps
// with single triangles to avoid zero-area faces and invalid normals.
fn turned(batch: &mut Batch, profile: &[(f32, f32)], place: impl Fn(Vec3) -> Vec3) {
    const STEPS: usize = 20;
    for i in 0..STEPS {
        let point = |step, (depth, radius): (f32, f32)| {
            let (s, c) = (step as f32 * std::f32::consts::TAU / STEPS as f32).sin_cos();
            place(vec3(c * radius, -depth, s * radius))
        };
        for section in profile.windows(2) {
            let [a, b] = [section[0], section[1]];
            let [p, q, r, s] = [point(i, a), point(i + 1, a), point(i + 1, b), point(i, b)];
            if a.1 != 0. {
                batch.0.extend([p, q, r]);
            }
            if b.1 != 0. {
                batch.0.extend([p, r, s]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_descriptors_and_inheritance_require_a_complete_slot_table() {
        let mut d = 7u32.to_le_bytes().to_vec();
        for i in 0..7u32 {
            d.extend(i.to_le_bytes());
            d.extend((DEFAULT_STYLE as u16).to_le_bytes());
        }
        // Interior and hinge descriptors. The hinge cannot fill the exterior slot.
        for i in 0..7 {
            if i == 0 || i == 4 {
                d.extend([1, 0xcd, 0xab, 0x72, 0, 8, 0, 0, 0, i, 1, 2, 3]);
            } else {
                d.push(0);
            }
        }
        d.extend([0xfe, 0x7f, 0x50, 2]);
        let mut handles = Handles::read(&d).unwrap();
        assert!(handles.faces[1].spec.is_none());
        let default = Face {
            code: Some(6),
            spec: Some(b"default"),
        };
        handles.inherit(Handles {
            faces: [default; 2],
            setback: Some(2.25),
            height: Some(36.),
        });
        assert_eq!(handles.height, Some(37.));
        assert_eq!(handles.setback, Some(2.25));
        assert_eq!(handles.faces[0].spec.unwrap(), &[8, 0, 0, 0, 0, 1, 2, 3]);
        assert_eq!(handles.faces[1].spec.unwrap(), b"default");
        for end in 0..d.len() {
            assert!(Handles::read(&d[..end]).is_none());
        }
        for pos in [0, 4, 40, 46, 47, 51] {
            let mut malformed = d.clone();
            malformed[pos] = 0xff;
            assert!(Handles::read(&malformed).is_none());
        }
    }
}
