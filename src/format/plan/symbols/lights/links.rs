//! X18 wall-mounted objects carry reciprocal attachment records. A
//! placement heading alone can disagree with both copies of the side.
use super::*;

#[derive(Default)]
pub(in crate::plan) struct Links<'a> {
    walls: HashMap<(usize, usize), (Data<'a>, Data<'a>)>,
}

impl<'a> Links<'a> {
    pub(in crate::plan) fn wall(&mut self, floor: usize, index: usize, wall: Data<'a>) {
        if let Some(pair) = attachments(wall) {
            self.walls.insert((floor, index), pair);
        }
    }

    pub(super) fn reverse(
        &self,
        floor: usize,
        index: usize,
        fixture: Data,
        tangent: Vec2,
        heading: Vec2,
    ) -> Option<bool> {
        let &(host, rows) = self.walls.get(&(floor, index))?;
        let key = fixture.get(8..24)?;
        let tail = fixture.get(fixture.len().checked_sub(79)?..)?;
        if fixture.len() < 24 + 79
            || key == [0; 16]
            || tail[..8] != *b"\xc9\xff\xff\xff\x01\0\0\0"
            || &tail[8..24] != host
            || tail[26..28] != [2, 0]
        {
            return None;
        }
        let mut matches = rows.chunks_exact(20).filter(|row| &row[..16] == key);
        let row = matches.next()?;
        if matches.next().is_some() || row[16..18] != [2, 0] || row[18..20] != tail[24..26] {
            return None;
        }
        let right = match row[18..20] {
            [0, 0] => false,
            [1, 0] => true,
            _ => return None,
        };
        let side = heading.perp_dot(tangent);
        (side.abs() > 0.999).then_some((side > 0.) != right)
    }
}

fn attachments(wall: Data) -> Option<(Data, Data)> {
    let id = wall.get(8..24)?;
    if id == [0; 16] {
        return None;
    }
    let body = wall.get(24..wall.len().checked_sub(51)?)?;
    let at = memmem::rfind(body, id)?;
    let table = &body[at..];
    let count = u(table, 36);
    ((1..=4096).contains(&count) && table.len() == 40 + 20 * count).then(|| (id, &table[40..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(side: u8) -> (Vec<u8>, Vec<u8>) {
        let mut wall = vec![0; 24 + 40 + 20 + 51];
        wall[8..24].fill(7);
        wall[24..40].fill(7);
        wall[60] = 1;
        wall[64..80].fill(9);
        wall[80..84].copy_from_slice(&[2, 0, side, 0]);

        let mut lamp = vec![0; 24 + 79];
        lamp[8..24].fill(9);
        lamp[24..32].copy_from_slice(&[201, 255, 255, 255, 1, 0, 0, 0]);
        lamp[32..48].fill(7);
        lamp[48..52].copy_from_slice(&[side, 0, 2, 0]);
        (wall, lamp)
    }

    #[test]
    fn mounting_side_is_relative_to_the_host_direction() {
        let t = vec2(0.6, 0.8);
        let right = vec2(t.y, -t.x);
        for side in [0, 1] {
            let (wall, lamp) = pair(side);
            let mut links = Links::default();
            links.wall(2, 3, &wall);
            assert_eq!(links.reverse(2, 3, &lamp, t, right), Some(side == 0));
            assert_eq!(links.reverse(2, 3, &lamp, t, -right), Some(side == 1));
            assert_eq!(links.reverse(2, 3, &lamp, -t, right), Some(side == 1));
            assert_eq!(links.reverse(2, 3, &lamp, t, t), None);
            assert_eq!(links.reverse(1, 3, &lamp, t, right), None);
            assert_eq!(links.reverse(2, 1, &lamp, t, right), None);
        }
    }

    #[test]
    fn attachment_requires_unique_mutual_ids_and_agreeing_side() {
        let (wall, lamp) = pair(1);
        let resolve = |w: &[u8], l: &[u8]| {
            let mut links = Links::default();
            links.wall(0, 0, w);
            links.reverse(0, 0, l, Vec2::unit_y(), Vec2::unit_x())
        };
        for i in [8, 24, 60, 64, 80, 82] {
            let mut bad = wall.clone();
            bad[i] ^= 1;
            assert_eq!(resolve(&bad, &lamp), None);
        }
        for i in [8, 24, 32, 48, 50] {
            let mut bad = lamp.clone();
            bad[i] ^= 1;
            assert_eq!(resolve(&wall, &bad), None);
        }
        let mut duplicate = wall.clone();
        duplicate.splice(84..84, wall[64..84].iter().copied());
        duplicate[60] = 2;
        assert_eq!(resolve(&duplicate, &lamp), None);
        let (room, other) = pair(6);
        assert_eq!(resolve(&room, &other), None);
        for n in 0..wall.len() {
            assert_eq!(resolve(&wall[..n], &lamp), None);
        }
        for n in 0..lamp.len() {
            assert_eq!(resolve(&wall, &lamp[..n]), None);
        }
    }
}
