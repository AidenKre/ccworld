//! Data for `geo`: the world's fixed landmarks, scattered things and house colours, as
//! the art's whole-number world units turned into `Fx`.
//!
//! Must not know: anything but the numbers.

use ccworld_term::Rgb;

use super::super::fixed::{Fx, fx};
use super::{Ellipse, House};

/// World x the camera is centred on.
pub const CX: Fx = fx(136);
/// World y the camera is centred on.
pub const CY: Fx = fx(86);

/// The main body of the home island.
pub const BODY: Ellipse = Ellipse {
    cx: fx(136),
    cy: fx(86),
    rx: fx(80),
    ry: fx(30),
};

/// The point of land reaching east from the home island.
pub const EAST_POINT: Ellipse = Ellipse {
    cx: fx(204),
    cy: fx(74),
    rx: fx(24),
    ry: fx(11),
};

/// The harbour bay, which is sea even inside the island.
pub const BAY: Ellipse = Ellipse {
    cx: fx(130),
    cy: fx(118),
    rx: fx(30),
    ry: fx(11),
};

/// The crag the lighthouse stands on.
pub const CRAG: Ellipse = Ellipse {
    cx: fx(138),
    cy: fx(74),
    rx: fx(34),
    ry: fx(10),
};

/// The small islets round the home island; islet `i` is landmass `i + 1`.
pub const ISLETS: [Ellipse; 4] = [
    Ellipse {
        cx: fx(322),
        cy: fx(80),
        rx: fx(22),
        ry: fx(9),
    },
    Ellipse {
        cx: fx(-44),
        cy: fx(150),
        rx: fx(18),
        ry: fx(8),
    },
    Ellipse {
        cx: fx(364),
        cy: fx(140),
        rx: fx(26),
        ry: fx(10),
    },
    Ellipse {
        cx: fx(60),
        cy: fx(-10),
        rx: fx(20),
        ry: fx(7),
    },
];

/// The lighthouse.
pub const LIGHT: (Fx, Fx) = (fx(138), fx(76));
/// The church.
pub const CHURCH: (Fx, Fx) = (fx(182), fx(93));

/// Skerries as (x, y, width).
pub const SKERRIES: [(Fx, Fx, Fx); 14] = [
    (fx(240), fx(128), fx(8)),
    (fx(-60), fx(60), fx(8)),
    (fx(330), fx(110), fx(9)),
    (fx(-90), fx(120), fx(10)),
    (fx(400), fx(40), fx(8)),
    (fx(150), fx(180), fx(9)),
    (fx(20), fx(190), fx(8)),
    (fx(260), fx(196), fx(10)),
    (fx(-30), fx(10), fx(7)),
    (fx(200), fx(-8), fx(8)),
    (fx(48), fx(122), fx(8)),
    (fx(236), fx(70), fx(6)),
    (fx(124), fx(170), fx(7)),
    (fx(300), fx(172), fx(8)),
];

/// Drifting ice as (x, y, width).
pub const ICE: [(Fx, Fx, Fx); 18] = [
    (fx(226), fx(134), fx(10)),
    (fx(186), fx(44), fx(8)),
    (fx(140), fx(40), fx(6)),
    (fx(300), fx(60), fx(7)),
    (fx(16), fx(106), fx(8)),
    (fx(-50), fx(40), fx(9)),
    (fx(290), fx(124), fx(8)),
    (fx(-100), fx(150), fx(10)),
    (fx(300), fx(192), fx(9)),
    (fx(90), fx(172), fx(7)),
    (fx(380), fx(170), fx(9)),
    (fx(392), fx(120), fx(8)),
    (fx(-110), fx(70), fx(8)),
    (fx(180), fx(10), fx(7)),
    (fx(240), fx(162), fx(8)),
    (fx(190), fx(152), fx(8)),
    (fx(-20), fx(70), fx(7)),
    (fx(30), fx(10), fx(7)),
];

/// Pine trees as (x, y).
pub const PINES: [(Fx, Fx); 46] = [
    (fx(84), fx(70)),
    (fx(92), fx(66)),
    (fx(100), fx(64)),
    (fx(108), fx(62)),
    (fx(118), fx(61)),
    (fx(128), fx(60)),
    (fx(140), fx(60)),
    (fx(152), fx(61)),
    (fx(162), fx(62)),
    (fx(172), fx(64)),
    (fx(182), fx(66)),
    (fx(190), fx(64)),
    (fx(198), fx(66)),
    (fx(206), fx(68)),
    (fx(214), fx(70)),
    (fx(220), fx(74)),
    (fx(210), fx(76)),
    (fx(200), fx(74)),
    (fx(190), fx(72)),
    (fx(70), fx(82)),
    (fx(76), fx(78)),
    (fx(82), fx(84)),
    (fx(64), fx(86)),
    (fx(112), fx(70)),
    (fx(120), fx(68)),
    (fx(160), fx(69)),
    (fx(168), fx(72)),
    (fx(126), fx(66)),
    (fx(178), fx(76)),
    (fx(106), fx(78)),
    (fx(98), fx(82)),
    (fx(172), fx(82)),
    (fx(312), fx(77)),
    (fx(319), fx(75)),
    (fx(328), fx(77)),
    (fx(335), fx(80)),
    (fx(356), fx(137)),
    (fx(364), fx(135)),
    (fx(372), fx(137)),
    (fx(348), fx(141)),
    (fx(380), fx(140)),
    (fx(54), fx(-12)),
    (fx(62), fx(-13)),
    (fx(68), fx(-10)),
    (fx(-50), fx(148)),
    (fx(-38), fx(147)),
];

/// Street lamps as (x, y).
pub const LAMPS: [(Fx, Fx); 9] = [
    (fx(22), fx(88)),
    (fx(64), fx(88)),
    (fx(154), fx(138)),
    (fx(154), fx(114)),
    (fx(115), fx(124)),
    (fx(133), fx(126)),
    (fx(244), fx(88)),
    (fx(160), fx(106)),
    (fx(96), fx(104)),
];

/// Footpaths, each a list of (x, y) points.
pub const PATHS: [&[(Fx, Fx)]; 4] = [
    &[
        (fx(138), fx(76)),
        (fx(132), fx(88)),
        (fx(124), fx(93)),
        (fx(112), fx(100)),
        (fx(98), fx(102)),
        (fx(84), fx(98)),
        (fx(70), fx(92)),
    ],
    &[
        (fx(132), fx(88)),
        (fx(146), fx(93)),
        (fx(158), fx(100)),
        (fx(170), fx(104)),
    ],
    &[
        (fx(170), fx(104)),
        (fx(186), fx(100)),
        (fx(200), fx(94)),
        (fx(212), fx(90)),
    ],
    &[(fx(138), fx(76)), (fx(150), fx(80))],
];

/// Colour `RED` of the art.
pub const RED: Rgb = Rgb {
    r: 132,
    g: 46,
    b: 42,
};

/// Colour `DARK_RED` of the art.
pub const DARK_RED: Rgb = Rgb {
    r: 118,
    g: 40,
    b: 40,
};

/// Colour `OCHRE` of the art.
pub const OCHRE: Rgb = Rgb {
    r: 152,
    g: 114,
    b: 56,
};

/// Colour `BLUE` of the art.
pub const BLUE: Rgb = Rgb {
    r: 58,
    g: 84,
    b: 122,
};

/// Colour `WHITE` of the art.
pub const WHITE: Rgb = Rgb {
    r: 198,
    g: 200,
    b: 208,
};

/// Colour `GREEN` of the art.
pub const GREEN: Rgb = Rgb {
    r: 64,
    g: 104,
    b: 84,
};

/// Colour `SNOW` of the art.
pub const SNOW: Rgb = Rgb {
    r: 228,
    g: 236,
    b: 248,
};

/// Colour `SNOW_SHADE` of the art.
pub const SNOW_SHADE: Rgb = Rgb {
    r: 172,
    g: 190,
    b: 222,
};

/// Colour `INK` of the art.
pub const INK: Rgb = Rgb {
    r: 40,
    g: 42,
    b: 54,
};

/// Colour `SHADOW` of the art.
pub const SHADOW: Rgb = Rgb {
    r: 120,
    g: 140,
    b: 178,
};

/// The houses: position, width and wall colour.
pub const HOUSES: [House; 19] = [
    House {
        x: fx(150),
        y: fx(80),
        w: fx(7),
        wall: WHITE,
    },
    House {
        x: fx(98),
        y: fx(98),
        w: fx(8),
        wall: RED,
    },
    House {
        x: fx(110),
        y: fx(96),
        w: fx(7),
        wall: OCHRE,
    },
    House {
        x: fx(121),
        y: fx(98),
        w: fx(8),
        wall: BLUE,
    },
    House {
        x: fx(133),
        y: fx(96),
        w: fx(7),
        wall: DARK_RED,
    },
    House {
        x: fx(144),
        y: fx(98),
        w: fx(8),
        wall: WHITE,
    },
    House {
        x: fx(156),
        y: fx(96),
        w: fx(7),
        wall: GREEN,
    },
    House {
        x: fx(167),
        y: fx(99),
        w: fx(8),
        wall: RED,
    },
    House {
        x: fx(104),
        y: fx(105),
        w: fx(11),
        wall: DARK_RED,
    },
    House {
        x: fx(140),
        y: fx(104),
        w: fx(11),
        wall: OCHRE,
    },
    House {
        x: fx(76),
        y: fx(100),
        w: fx(7),
        wall: BLUE,
    },
    House {
        x: fx(86),
        y: fx(106),
        w: fx(8),
        wall: OCHRE,
    },
    House {
        x: fx(70),
        y: fx(93),
        w: fx(7),
        wall: RED,
    },
    House {
        x: fx(170),
        y: fx(109),
        w: fx(9),
        wall: DARK_RED,
    },
    House {
        x: fx(182),
        y: fx(103),
        w: fx(7),
        wall: OCHRE,
    },
    House {
        x: fx(192),
        y: fx(98),
        w: fx(8),
        wall: BLUE,
    },
    House {
        x: fx(200),
        y: fx(91),
        w: fx(7),
        wall: RED,
    },
    House {
        x: fx(318),
        y: fx(86),
        w: fx(7),
        wall: RED,
    },
    House {
        x: fx(362),
        y: fx(143),
        w: fx(7),
        wall: OCHRE,
    },
];
