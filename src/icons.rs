//! 2.5D illustrations built from a few solids, and brand logos on a tile. A diagram selects one by name
//! and can never supply geometry or markup.
//!
//! Axes: x runs down-right, y runs down-left and z rises. The origin is the
//! centre of the footprint, so the same drawing stands on a card or a slab.
use std::fmt::Write;

pub struct Icon {
    pub name: &'static str,
    pub label: &'static str,
    draw: fn(&mut Art),
}

const NAVY: &str = "#2f3f86";
const BLUE: &str = "#2f6fde";
const SKY: &str = "#93bcf8";
const MINT: &str = "#5ed0c6";
const PAPER: &str = "#edf3fd";
const STEEL: &str = "#b7c4d8";
const AMBER: &str = "#f3b04c";
const RED: &str = "#d9493d";

type Point = (f32, f32, f32);
/// Opposite corners of a rectangle on one face, along the face's own axes.
type Area = (f32, f32, f32, f32);

fn shade(color: &str, amount: f32) -> String {
    let channel = |i: usize| {
        let value = u8::from_str_radix(&color[i..i + 2], 16).unwrap_or(0);
        (f32::from(value) * (1. - amount)).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", channel(1), channel(3), channel(5))
}

#[derive(Default)]
struct Art(String);

impl Art {
    fn points(&mut self, points: &[Point]) {
        for &(x, y, z) in points {
            write!(self.0, "{:.1},{:.1} ", (x - y) * 0.866, (x + y) * 0.5 - z).unwrap();
        }
    }

    // Single quotes keep the artwork out of theme swaps and node palettes.
    fn face(&mut self, points: &[Point], color: &str) {
        self.0.push_str("<polygon points='");
        self.points(points);
        write!(
            self.0,
            "' fill='{color}' stroke='{color}' stroke-width='.6' stroke-linejoin='round'/>"
        )
        .unwrap();
    }

    fn line(&mut self, points: &[Point], color: &str, width: f32) {
        self.0.push_str("<polyline points='");
        self.points(points);
        write!(self.0, "' fill='none' stroke='{color}' stroke-width='{width}' stroke-linecap='round' stroke-linejoin='round'/>").unwrap();
    }

    fn top(&mut self, z: f32, (x0, y0, x1, y1): Area, color: &str) {
        self.face(&[(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], color);
    }

    /// The face that looks down-left, at a fixed y.
    fn front(&mut self, y: f32, (x0, z0, x1, z1): Area, color: &str) {
        self.face(&[(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)], color);
    }

    /// The face that looks down-right, at a fixed x.
    fn side(&mut self, x: f32, (y0, z0, y1, z1): Area, color: &str) {
        self.face(&[(x, y0, z0), (x, y1, z0), (x, y1, z1), (x, y0, z1)], color);
    }

    fn disc(&mut self, y: f32, (x, z): (f32, f32), r: f32, color: &str) {
        self.face(
            &ring(r, 20)
                .map(|(a, b)| (x + a, y, z + b))
                .collect::<Vec<_>>(),
            color,
        );
    }

    fn block(&mut self, (x, y, z): Point, (w, d, h): Point, color: &str) {
        self.front(y + d, (x, z, x + w, z + h), &shade(color, 0.14));
        self.side(x + w, (y, z, y + d, z + h), &shade(color, 0.3));
        self.top(z + h, (x, y, x + w, y + d), color);
    }

    /// A thin board standing on its edge, facing down-left.
    fn board(&mut self, (w, h): (f32, f32), color: &str) {
        self.block((-w / 2., -2., 0.), (w, 4., h), color);
        self.front(2., (-w / 2., 0., w / 2., h), color);
        let (l, r) = (-w / 2., w / 2.);
        self.line(
            &[
                (l, 2., 0.),
                (r, 2., 0.),
                (r, 2., h),
                (l, 2., h),
                (l, 2., 0.),
            ],
            &shade(color, 0.2),
            0.7,
        );
    }

    fn cylinder(&mut self, (x, y, z): Point, r: f32, h: f32, color: &str) {
        let (cx, cy) = ((x - y) * 0.866, (x + y) * 0.5 - z);
        let (rx, ry) = (r * 1.2247, r * std::f32::consts::FRAC_1_SQRT_2);
        let top = cy - h;
        let (left, right) = (cx - rx, cx + rx);
        let split = cx + rx * 0.25;
        let edge = cy + ry * 0.968;
        write!(self.0, "<path d='M{left:.1} {top:.1}V{cy:.1}A{rx:.1} {ry:.1} 0 0 0 {right:.1} {cy:.1}V{top:.1}Z' fill='{}'/><path d='M{split:.1} {top:.1}V{edge:.1}A{rx:.1} {ry:.1} 0 0 0 {right:.1} {cy:.1}V{top:.1}Z' fill='{}'/><ellipse cx='{cx:.1}' cy='{top:.1}' rx='{rx:.1}' ry='{ry:.1}' fill='{color}'/>", shade(color, 0.12), shade(color, 0.28)).unwrap();
    }

    fn ball(&mut self, (x, y, z): Point, r: f32, color: &str) {
        let (cx, cy) = ((x - y) * 0.866, (x + y) * 0.5 - z);
        write!(self.0, "<circle cx='{cx:.1}' cy='{cy:.1}' r='{r}' fill='{}'/><circle cx='{:.1}' cy='{:.1}' r='{:.1}' fill='{color}'/>", shade(color, 0.2), cx - r * 0.14, cy - r * 0.14, r * 0.84).unwrap();
    }

    /// Any outline in the x-z plane, thickened towards the viewer.
    fn plate(&mut self, outline: &[(f32, f32)], depth: f32, color: &str) {
        let at = |y: f32| outline.iter().map(|&(x, z)| (x, y, z)).collect::<Vec<_>>();
        for step in 0..=depth as i32 {
            self.face(&at(step as f32 - depth / 2.), &shade(color, 0.28));
        }
        self.face(&at(depth / 2.), color);
    }

    /// A brand mark on an upright rounded tile. The mark is a 24 px glyph.
    fn logo(&mut self, tile: &str, ink: &str, path: &str) {
        let (half, corner, depth) = (19., 6., 9.);
        let outline: Vec<_> = ring(corner, 32)
            .map(|(x, z)| {
                let side = half - corner;
                (x + side.copysign(x), z + half + side.copysign(z))
            })
            .collect();
        self.plate(&outline, depth, tile);
        // 24 px across the front face, which runs down-right at 30 degrees.
        let left = (-12. - depth / 2.) * 0.866;
        let top = (-12. + depth / 2.) * 0.5 - half - 12.;
        write!(
            self.0,
            "<path transform='matrix(.866 .5 0 1 {left:.2} {top:.2})' d='{path}' fill='{ink}'/>"
        )
        .unwrap();
    }

    fn person(&mut self, (x, y, z): Point, size: f32, color: &str) {
        self.cylinder((x, y, z), 10. * size, 17. * size, color);
        self.ball((x, y, z + 32. * size), 9.5 * size, &shade(PAPER, 0.04));
    }

    fn rows(&mut self, y: f32, x0: f32, x1: f32, heights: &[f32], color: &str) {
        for &z in heights {
            self.line(&[(x0, y, z), (x1, y, z)], color, 1.8);
        }
    }

    fn tick(&mut self, y: f32, (x, z): (f32, f32), size: f32, color: &str, width: f32) {
        self.line(
            &[
                (x - size, y, z),
                (x - size * 0.25, y, z - size * 0.8),
                (x + size, y, z + size * 0.9),
            ],
            color,
            width,
        );
    }
}

fn ring(r: f32, steps: u16) -> impl Iterator<Item = (f32, f32)> {
    (0..steps).map(move |i| {
        let angle = f32::from(i) * std::f32::consts::TAU / f32::from(steps);
        (r * angle.cos(), r * angle.sin())
    })
}

pub const ICONS: &[Icon] = &[
    Icon {
        name: "person",
        label: "사용자",
        draw: |a| a.person((0., 0., 0.), 1.15, BLUE),
    },
    Icon {
        name: "team",
        label: "팀",
        draw: |a| {
            a.person((-13., -5., 0.), 0.85, SKY);
            a.person((5., -13., 0.), 0.85, SKY);
            a.person((4., 5., 0.), 1., BLUE);
        },
    },
    Icon {
        name: "document",
        label: "문서",
        draw: |a| {
            a.board((30., 40.), PAPER);
            a.front(2., (-15., 33., 15., 40.), BLUE);
            a.rows(2., -10., 10., &[26., 20., 14.], STEEL);
            a.rows(2., -10., 2., &[8.], STEEL);
        },
    },
    Icon {
        name: "checklist",
        label: "검토",
        draw: |a| {
            a.board((32., 40.), PAPER);
            a.block((-7., -3., 37.), (14., 6., 6.), NAVY);
            for z in [29., 19., 9.] {
                a.tick(2., (-9., z), 3., BLUE, 2.2);
                a.rows(2., -2., 11., &[z], STEEL);
            }
        },
    },
    Icon {
        name: "stamp",
        label: "결재",
        draw: |a| {
            a.block((-20., -16., 0.), (40., 32., 2.), PAPER);
            a.line(
                &ring(6., 24)
                    .chain([(6., 0.)])
                    .map(|(x, y)| (x + 10., y + 7., 2.))
                    .collect::<Vec<_>>(),
                RED,
                2.,
            );
            a.cylinder((-6., -4., 2.), 10., 6., RED);
            a.cylinder((-6., -4., 8.), 9., 6., NAVY);
            a.cylinder((-6., -4., 14.), 4., 14., NAVY);
            a.ball((-6., -4., 32.), 7., NAVY);
        },
    },
    Icon {
        name: "mail",
        label: "메일",
        draw: |a| {
            a.board((40., 28.), PAPER);
            a.face(&[(-20., 2., 28.), (20., 2., 28.), (0., 2., 11.)], SKY);
            a.line(&[(-20., 2., 28.), (0., 2., 11.), (20., 2., 28.)], BLUE, 1.8);
        },
    },
    Icon {
        name: "calendar",
        label: "일정",
        draw: |a| {
            a.board((34., 34.), PAPER);
            a.front(2., (-17., 25., 17., 34.), RED);
            for z in [19., 12., 5.] {
                for x in [-12., -4., 4., 12.] {
                    let color = if (x, z) == (4., 12.) { BLUE } else { STEEL };
                    a.front(2., (x - 2.2, z - 2., x + 2.2, z + 2.), color);
                }
            }
        },
    },
    Icon {
        name: "card",
        label: "결제 카드",
        draw: |a| {
            a.board((42., 28.), BLUE);
            a.front(2., (-21., 19., 21., 24.), NAVY);
            a.front(2., (-16., 9., -8., 15.), AMBER);
            a.rows(2., -2., 15., &[7.], PAPER);
        },
    },
    Icon {
        name: "coins",
        label: "정산",
        draw: |a| {
            for (x, y, count) in [(-9., -9., 7), (11., -5., 4), (-3., 11., 3)] {
                for i in 0..count {
                    let color = if i % 2 == 0 {
                        shade(AMBER, 0.1)
                    } else {
                        AMBER.into()
                    };
                    a.cylinder((x, y, i as f32 * 4.5), 9., 4.5, &color);
                }
            }
        },
    },
    Icon {
        name: "package",
        label: "상자",
        draw: |a| {
            a.block((-16., -16., 0.), (32., 32., 27.), AMBER);
            a.top(27., (-4., -16., 4., 16.), PAPER);
            a.front(16., (-4., 17., 4., 27.), &shade(PAPER, 0.1));
            a.side(16., (-11., 5., 2., 12.), &shade(PAPER, 0.16));
        },
    },
    Icon {
        name: "truck",
        label: "배송",
        draw: |a| {
            a.block((-22., -9., 4.), (44., 18., 3.), NAVY);
            a.block((-22., -9., 7.), (27., 18., 21.), PAPER);
            a.front(9., (-22., 13., 5., 17.), MINT);
            a.block((6., -9., 7.), (16., 18., 14.), BLUE);
            a.front(9., (10., 13., 19., 19.), PAPER);
            a.side(22., (-7., 13., 7., 19.), &shade(PAPER, 0.12));
            for x in [-13., 13.] {
                a.disc(10., (x, 4.), 5., NAVY);
                a.disc(10., (x, 4.), 2., STEEL);
            }
        },
    },
    Icon {
        name: "store",
        label: "매장",
        draw: |a| {
            a.block((-20., -14., 0.), (40., 24., 28.), PAPER);
            a.front(10., (-15., 0., -5., 16.), NAVY);
            a.front(10., (0., 5., 15., 16.), SKY);
            for i in 0..5 {
                let x = -20. + i as f32 * 8.;
                let color = if i % 2 == 0 { BLUE } else { PAPER };
                a.face(
                    &[
                        (x, 10., 28.),
                        (x + 8., 10., 28.),
                        (x + 8., 18., 19.),
                        (x, 18., 19.),
                    ],
                    color,
                );
            }
            a.face(
                &[(20., 10., 28.), (20., 18., 19.), (20., 10., 19.)],
                &shade(BLUE, 0.3),
            );
        },
    },
    Icon {
        name: "building",
        label: "회사",
        draw: |a| {
            a.block((-14., -14., 0.), (28., 28., 44.), SKY);
            for z in [34., 25., 16.] {
                for u in [-10., -2., 6.] {
                    a.front(14., (u, z, u + 5., z + 5.), PAPER);
                    a.side(14., (u - 1., z, u + 4., z + 5.), &shade(PAPER, 0.14));
                }
            }
            a.front(14., (-4., 0., 4., 10.), NAVY);
        },
    },
    Icon {
        name: "chart",
        label: "보고서",
        draw: |a| {
            a.block((-21., -13., 0.), (42., 26., 3.), PAPER);
            a.block((-17., -5., 3.), (9., 10., 12.), MINT);
            a.block((-4., -5., 3.), (9., 10., 23.), BLUE);
            a.block((9., -5., 3.), (9., 10., 34.), NAVY);
        },
    },
    Icon {
        name: "laptop",
        label: "노트북",
        draw: |a| {
            a.block((-20., -13., 0.), (40., 28., 3.), STEEL);
            a.top(3., (-16., -6., 16., 5.), NAVY);
            a.block((-20., -16., 3.), (40., 3., 27.), STEEL);
            a.front(-13., (-20., 3., 20., 30.), NAVY);
            a.front(-13., (-17., 6., 17., 27.), BLUE);
            a.rows(-13., -12., 4., &[21., 16.], PAPER);
            a.rows(-13., -12., -4., &[11.], MINT);
        },
    },
    Icon {
        name: "phone",
        label: "휴대폰",
        draw: |a| {
            a.board((22., 42.), NAVY);
            a.front(2., (-9., 6., 9., 38.), SKY);
            a.front(2., (-6., 25., 6., 34.), PAPER);
            a.front(2., (-6., 10., 6., 15.), BLUE);
        },
    },
    Icon {
        name: "browser",
        label: "웹 화면",
        draw: |a| {
            a.board((44., 32.), PAPER);
            a.front(2., (-22., 25., 22., 32.), NAVY);
            for (x, color) in [(-18., RED), (-13.5, AMBER), (-9., MINT)] {
                a.disc(2., (x, 28.5), 1.5, color);
            }
            a.front(2., (-17., 6., -3., 20.), SKY);
            a.rows(2., 2., 16., &[18., 13.], STEEL);
            a.rows(2., 2., 10., &[8.], STEEL);
        },
    },
    Icon {
        name: "server",
        label: "서버",
        draw: |a| {
            for z in [0., 14., 28.] {
                a.block((-16., -16., z), (32., 32., 12.), NAVY);
                a.rows(16., -11., 1., &[z + 6.], SKY);
                a.disc(16., (7., z + 6.), 1.7, MINT);
                a.disc(16., (12., z + 6.), 1.7, AMBER);
            }
        },
    },
    Icon {
        name: "database",
        label: "데이터베이스",
        draw: |a| {
            for (z, color) in [(0., BLUE), (13., BLUE), (26., SKY)] {
                a.cylinder((0., 0., z), 18., 11., color);
            }
        },
    },
    Icon {
        name: "cloud",
        label: "클라우드",
        draw: |a| {
            for (dy, color) in [(3., shade(SKY, 0.12)), (0., shade(SKY, -0.12))] {
                for (x, y, r) in [(-17., -13., 11.), (-3., -23., 15.), (14., -17., 11.)] {
                    write!(
                        a.0,
                        "<circle cx='{x}' cy='{}' r='{r}' fill='{color}'/>",
                        y + dy
                    )
                    .unwrap();
                }
                write!(
                    a.0,
                    "<rect x='-28' y='{}' width='54' height='14' rx='7' fill='{color}'/>",
                    -16. + dy
                )
                .unwrap();
            }
        },
    },
    Icon {
        name: "chip",
        label: "자동 처리",
        draw: |a| {
            for i in 0..4 {
                let u = -13.5 + i as f32 * 8.;
                a.block((-21., u, 3.), (42., 3., 2.), STEEL);
                a.block((u, -21., 3.), (3., 42., 2.), STEEL);
            }
            a.block((-17., -17., 2.), (34., 34., 8.), NAVY);
            a.block((-9., -9., 10.), (18., 18., 4.), MINT);
        },
    },
    Icon {
        name: "queue",
        label: "대기열",
        draw: |a| {
            for (x, color) in [(-22., SKY), (-7., BLUE), (8., NAVY)] {
                a.block((x, -10., 0.), (12., 20., 20.), color);
            }
        },
    },
    Icon {
        name: "gear",
        label: "처리",
        draw: |a| {
            let teeth: Vec<_> = (0..32)
                .map(|i| {
                    let angle = (i as f32 + 0.5) * std::f32::consts::TAU / 32.;
                    let r = if i / 2 % 2 == 0 { 20. } else { 15. };
                    (r * angle.cos(), 21. + r * angle.sin())
                })
                .collect();
            a.plate(&teeth, 8., BLUE);
            a.disc(4., (0., 21.), 7., NAVY);
            a.disc(4., (0.8, 21.8), 5.4, PAPER);
        },
    },
    Icon {
        name: "lock",
        label: "잠금",
        draw: |a| {
            let arc: Vec<_> = (0..=12)
                .map(|i| {
                    let angle = i as f32 * std::f32::consts::PI / 12.;
                    (9. * angle.cos(), 0., 28. + 11. * angle.sin())
                })
                .collect();
            a.line(
                &[&[(9., 0., 20.)], &arc[..], &[(-9., 0., 20.)]].concat(),
                &shade(STEEL, 0.2),
                5.,
            );
            a.block((-15., -8., 0.), (30., 16., 23.), AMBER);
            a.disc(8., (0., 13.), 3.4, NAVY);
            a.front(8., (-1.4, 5., 1.4, 12.), NAVY);
        },
    },
    Icon {
        name: "shield",
        label: "보안",
        draw: |a| {
            let shape = [
                (0., 0.),
                (10., 7.),
                (16., 17.),
                (16., 36.),
                (0., 42.),
                (-16., 36.),
                (-16., 17.),
                (-10., 7.),
            ];
            a.plate(&shape, 7., MINT);
            a.tick(3.5, (0., 22.), 7., PAPER, 4.);
        },
    },
    Icon {
        name: "bell",
        label: "알림",
        draw: |a| {
            a.ball((0., 0., 4.), 4.5, NAVY);
            write!(
                a.0,
                "<path d='M-22 -7C-14 -13 -15 -21 -14 -29C-13 -39 -7 -44 0 -44C7 -44 13 -39 14 -29C15 -21 14 -13 22 -7A22 11 0 0 1 -22 -7Z' fill='{}'/><path d='M3 -44C9 -43 13 -38 14 -29C15 -21 14 -13 22 -7A22 11 0 0 1 9 3C6 -12 8 -30 3 -44Z' fill='{}'/>",
                AMBER,
                shade(AMBER, 0.2)
            )
            .unwrap();
            a.ball((0., 0., 46.), 3.4, NAVY);
        },
    },
];

/// Brand marks. Trademarks belong to their owners, see icons/LOGO-LICENSE.
pub const LOGOS: &[Icon] = include!("icons/logos.rs");

pub fn all() -> impl Iterator<Item = &'static Icon> {
    ICONS.iter().chain(LOGOS)
}

pub fn find(name: &str) -> Option<&'static Icon> {
    all().find(|icon| icon.name == name)
}

pub fn names() -> String {
    all().map(|icon| icon.name).collect::<Vec<_>>().join(" ")
}

impl Icon {
    pub(crate) fn markup(&self) -> String {
        let mut art = Art::default();
        (self.draw)(&mut art);
        art.0
    }

    pub fn svg(&self) -> String {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-40 -60 80 84' width='80' height='84'>{}</svg>",
            self.markup()
        )
    }
}
