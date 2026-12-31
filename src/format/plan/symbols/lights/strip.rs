//! Under-cabinet lights with a single centred width stretch plane.
//! The attachment is the definition origin. A projecting switch can
//! shift the bounding box away from it.
use super::*;

pub(super) struct Strip {
    extension: f32,
    depth_scale: f32,
    height_scale: f32,
    mirrored: bool,
}

impl Strip {
    pub(super) fn read(d: Data, min: Vec3, extent: Vec3, mirrored: bool) -> Option<Self> {
        let size = xyz(d);
        let scale = xyz(d.get(24..)?);
        let max = min + extent;
        // Only the centred, lengthened X18 variant has been corroborated.
        // Other stretch settings retain the existing proportional placement.
        if d.get(120..123)? != [1, 0, 0]
            || u(d, 48) != 0
            || (size - extent).magnitude() > 0.001
            || (min.x + max.x).abs() > 0.001
            || min.y > 0.
            || max.y < 0.
            || max.z.abs() > 0.001
            || scale.x < 1.
        {
            return None;
        }
        Some(Self {
            extension: size.x * (scale.x - 1.) * 0.5,
            depth_scale: scale.y,
            height_scale: scale.z,
            mirrored,
        })
    }

    pub(super) fn place(
        &self,
        vertices: Data,
        axis: Line,
        top: f32,
        positions: &mut [Vec3],
        indices: &mut [u32],
    ) {
        for (dest, v) in positions.iter_mut().zip(vertices.as_chunks::<48>().0) {
            let p = xyz(v);
            let x = if p.x.abs() < 0.002 {
                p.x
            } else {
                p.x + p.x.signum() * self.extension
            };
            let at = axis.at(-p.y * self.depth_scale, if self.mirrored { -x } else { x });
            *dest = world(at, top + p.z * self.height_scale);
        }
        if self.mirrored {
            for face in indices.chunks_exact_mut(3) {
                face.swap(1, 2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor() -> [u8; 123] {
        let mut d = [0; 123];
        for (i, n) in [16f64, 1., 2., 1.5, 2., 1.25].into_iter().enumerate() {
            d[i * 8..i * 8 + 8].copy_from_slice(&n.to_le_bytes());
        }
        d[120] = 1;
        d
    }

    #[test]
    fn centred_cut_keeps_end_details_and_the_definition_origin() {
        let mut vertices = vec![];
        for x in [-7f64, 0., 6., 7.] {
            for n in [x, -0.6, -1.] {
                vertices.extend(n.to_le_bytes());
            }
            vertices.extend([0; 24]);
        }
        let axis = Line {
            origin: vec2(15., 20.),
            dir: Vec2::unit_y(),
            len: 2.,
        };
        for mirrored in [false, true] {
            let strip = Strip::read(
                &descriptor(),
                vec3(-8., -0.6, -2.),
                vec3(16., 1., 2.),
                mirrored,
            )
            .unwrap();
            let mut positions = [Vec3::zero(); 4];
            let mut indices = [5, 6, 7, 6, 7, 8];
            strip.place(&vertices, axis, 50., &mut positions, &mut indices);
            for (p, x) in positions.into_iter().zip([-11., 0., 10., 11.]) {
                let expected = world(axis.at(1.2, if mirrored { -x } else { x }), 48.75);
                assert!((p - expected).magnitude() < 0.00001);
            }
            assert_eq!(
                indices,
                if mirrored {
                    [5, 7, 6, 6, 8, 7]
                } else {
                    [5, 6, 7, 6, 7, 8]
                }
            );
        }
    }

    #[test]
    fn unsupported_stretch_or_registration_keeps_proportional_fit() {
        let fits = |d: &[u8], min| Strip::read(d, min, vec3(16., 1., 2.), false).is_some();
        let min = vec3(-8., -0.6, -2.);
        let mut d = descriptor();
        assert!(!fits(&d[..122], min));
        assert!(!fits(&d, min + Vec3::unit_z()));
        assert!(!fits(&d, min + Vec3::unit_x()));
        for index in [48, 120, 121, 122] {
            d[index] ^= 1;
            assert!(!fits(&d, min));
            d[index] ^= 1;
        }
        d[24..32].copy_from_slice(&0.5f64.to_le_bytes());
        assert!(!fits(&d, min));
    }
}
