//! Дополнительная геометрия для макрообъектива. Один шаг схемы Loop
//! сглаживает силуэт и ноздри. Те же коэффициенты для нейтрального лица
//! и всех выражений гарантируют непрерывность контура во время глотка.
use super::*;
use std::collections::BTreeMap;

/// Неподвижные относительно головы или туловища сетки разбиваем на
/// участки. Шар каждого участка охватывает все его узлы, включая общую
/// кромку. Между кадрами меняется только проекция и освещение.
pub(super) struct Node3D {
    pub p: V,
    pub n: V,
    pub uv: V,
    pub factor: f32,
}
pub(super) struct Tile {
    pub center: V,
    pub radius: f32,
    stride: usize,
    nodes: Vec<Node3D>,
}

const TILE_COLS: usize = 10;

pub(super) fn tiles(cols: usize, rows: usize, f: impl Fn(f32, f32) -> Node3D) -> Vec<Tile> {
    let mut result = Vec::new();
    for top in (0..rows).step_by(5) {
        for left in (0..cols).step_by(TILE_COLS) {
            let right = (left + TILE_COLS).min(cols);
            let bottom = (top + 5).min(rows);
            let stride = right + 1 - left;
            let mut nodes = Vec::with_capacity(stride * (bottom + 1 - top));
            let mut sum = V::default();
            for j in top..=bottom {
                for i in left..=right {
                    let node = f(i as f32 / cols as f32, j as f32 / rows as f32);
                    sum = sum + node.p;
                    nodes.push(node);
                }
            }
            let center = sum * (1. / nodes.len() as f32);
            let radius = nodes
                .iter()
                .map(|n| {
                    let d = n.p - center;
                    d.dot(d)
                })
                .fold(0., f32::max)
                .sqrt();
            result.push(Tile {
                center,
                radius,
                stride,
                nodes,
            });
        }
    }
    result
}

impl Tile {
    pub fn draw(&self, sc: &mut Scene, shade: impl Fn(&Scene, &Node3D) -> Vertex) {
        let mut line = [Vertex::default(); TILE_COLS + 1];
        for (j, row) in self.nodes.chunks_exact(self.stride).enumerate() {
            let mut prev = Vertex::default();
            let mut corner = prev;
            for (i, node) in row.iter().enumerate() {
                let next = shade(sc, node);
                let top = line[i];
                if j > 0 && i > 0 {
                    sc.tri(corner, top, next, 1.);
                    sc.tri(corner, next, prev, 1.);
                }
                prev = next;
                corner = top;
                line[i] = next;
            }
        }
    }
}

impl Node {
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            origin: lerp(self.origin, b.origin, t),
            jaw: lerp(self.jaw, b.jaw, t),
            eyelid: lerp(self.eyelid, b.eyelid, t),
            smile: lerp(self.smile, b.smile, t),
            bend: self.bend + (b.bend - self.bend) * t,
        }
    }
}
pub(super) fn close_mesh() -> &'static Mesh {
    static SUBDIVIDED: OnceLock<Mesh> = OnceLock::new();
    SUBDIVIDED.get_or_init(|| {
        let mesh = head();
        let mut around = vec![Vec::<usize>::new(); mesh.nodes.len()];
        let mut edges = BTreeMap::new();
        let mut nodes = mesh.nodes.clone();
        let mut faces = Vec::new();
        for &[a, b, c] in &mesh.faces {
            let mut half = |i: usize, j: usize, opposite: usize| {
                let key = (i.min(j), i.max(j));
                if let Some(&(mid, other)) = edges.get(&key) {
                    let between = Node::mix(mesh.nodes[other], mesh.nodes[opposite], 0.5);
                    nodes[mid] = Node::mix(nodes[mid], between, 0.25);
                    mid
                } else {
                    let mid = nodes.len();
                    nodes.push(mesh.nodes[i].mix(mesh.nodes[j], 0.5));
                    edges.insert(key, (mid, opposite));
                    around[i].push(j);
                    around[j].push(i);
                    mid
                }
            };
            let (ab, bc, ca) = (half(a, b, c), half(b, c, a), half(c, a, b));
            faces.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ca, ab, bc]]);
        }
        for (i, adjacent) in around.iter().enumerate() {
            let Some(&j) = adjacent.first() else { continue };
            let mut mean = mesh.nodes[j];
            for (k, &index) in adjacent.iter().enumerate().skip(1) {
                mean = mean.mix(mesh.nodes[index], 1. / (k + 1) as f32);
            }
            nodes[i] = nodes[i].mix(mean, if adjacent.len() == 3 { 0.5625 } else { 0.375 });
        }
        Mesh { nodes, faces }
    })
}

// Декорреляция координат для мелких пор, веснушек и складок губ.
// Гладкий шум на трёх масштабах остаётся на коже при поворотах.
fn hash(x: u32, y: u32) -> f32 {
    let seed = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x75bcd15);
    ((seed ^ (seed >> 16)).wrapping_mul(0x7feb352d) >> 24) as f32 * (1. / 255.) - 0.5
}
fn noise(x: f32, y: f32) -> f32 {
    let (a, b) = (x as u32, y as u32);
    let u = fade(x - a as f32, 0., 1.);
    let v = fade(y - b as f32, 0., 1.);
    let l = hash(a, b) * (1. - u) + hash(a + 1, b) * u;
    let r = hash(a, b + 1) * (1. - u) + hash(a + 1, b + 1) * u;
    l + (r - l) * v
}

impl Pose {
    pub(super) fn detail(&self, sc: &mut Scene) {
        let start = (sc.center - 379.).max(17.) as usize;
        let end = ((sc.center + 379.) as usize).min(sc.width - 17);
        let right = sc.right.lean(-self.angle);
        let toward = sc.forward.lean(-self.angle);
        let inv = 1. / sc.scale;
        let depth = &sc.depth;
        for j in 17..H - 17 {
            let fy = (H as f32 * 0.5 - j as f32) * inv;
            for i in start..end {
                let k = j * sc.width + i;
                let z = depth[k];
                if z < -0.23 {
                    continue;
                }
                let c = &mut sc.pixels[k * 4..k * 4 + 3];
                let fx = (i as f32 - sc.center) * inv;
                let x = fx * (1. - 0.035 * z) * right.0 + z * toward.0;
                let a = x * 537. + 810.;
                let b = fy * 527. + 480.;
                let n = hash(a as u32, b as u32);
                let grain = noise(a * 0.38, b * 0.38);
                let low = noise(a * 0.043, b * 0.043);
                // Парные выборки глубины компенсируют наклон плоских участков.
                // Получаем мягкую тень в уголках рта, у крыльев носа и зубов.
                let recess = |d: usize| {
                    let p = (depth[k + d] - z).clamp(-0.09, 0.09);
                    let q = (depth[k - d] - z).clamp(-0.09, 0.09);
                    (p + q - 0.001).max(0.)
                };
                let shadow = (1.03 * (recess(15) + recess(15 * sc.width))
                    + 1.88 * (recess(5) + recess(5 * sc.width))
                    + 0.81 * (recess(10 * sc.width + 10) + recess(10 * sc.width - 10)))
                .min(0.35);
                let mut value = n * 6.2 + grain * 5.2 + low * 4.2;
                let mut warmth = low * 3.;
                if c[2] > 85 && c[2] as f32 > c[1] as f32 * 1.72 && fy.abs() < 0.34 && x.abs() < 0.3
                {
                    let q = fade((x * 3.1).powi(2) + (fy * 3.02).powi(2), 1.25, 0.87)
                        * fade(fy.abs(), 0.13, 0.196);
                    let crease = noise(
                        (x * (1. - fy.abs() * 0.8) + 0.4) * 226. + grain * 0.32,
                        b * 0.046,
                    );
                    let damp = fade(fy, -0.149, -0.216) * fade(fy, -0.279, -0.228);
                    let reflection = fade(n * 0.5 + crease * 0.7 + grain * 0.32, 0.18, 0.55) * damp;
                    value += q * (17. * crease + 53. * reflection);
                    warmth += q * 3.;
                } else if c[2] > 140 {
                    let spots = fade(grain + 0.38 * low, 0.415, 0.61) * fade(x.abs(), 0.135, 0.44);
                    value -= spots * 21.;
                    warmth += 1.3 * spots;
                }
                let blend = fade(
                    (i - start).min(end - i).min(j - 17).min(H - 17 - j) as f32,
                    0.,
                    13.,
                );
                for (idx, ch) in c.iter_mut().enumerate() {
                    let v = *ch as f32;
                    let warm = idx as f32 - 1.;
                    *ch = (v + blend * (value + warm * warmth - v * shadow * (0.88 - 0.12 * warm)))
                        as u8;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subdivision_keeps_the_expression_rig() {
        let model = close_mesh();
        assert_eq!(model.faces.len(), 4 * head().faces.len());
        assert!(model.faces.iter().flatten().all(|i| *i < model.nodes.len()));
        assert!(model.nodes.iter().all(|n| (0.0..=1.0).contains(&n.bend)));
    }
}
