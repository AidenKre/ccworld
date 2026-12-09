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
    cx: fx(137),
    cy: fx(84),
    rx: fx(60),
    ry: fx(23),
};

/// The point of land reaching east from the home island.
pub const EAST_POINT: Ellipse = Ellipse {
    cx: fx(188),
    cy: fx(75),
    rx: fx(18),
    ry: fx(8),
};

/// The harbour bay, which is sea even inside the island.
pub const BAY: Ellipse = Ellipse {
    cx: fx(132),
    cy: fx(108),
    rx: fx(22),
    ry: fx(8),
};

/// The crag the lighthouse stands on.
pub const CRAG: Ellipse = Ellipse {
    cx: fx(138),
    cy: fx(75),
    rx: fx(26),
    ry: fx(8),
};

/// The small islets round the home island; islet `i` is landmass `i + 1`.
pub const ISLETS: [Ellipse; 4] = [
    Ellipse {
        cx: fx(334),
        cy: fx(98),
        rx: fx(22),
        ry: fx(9),
    },
    Ellipse {
        cx: fx(-62),
        cy: fx(100),
        rx: fx(18),
        ry: fx(8),
    },
    Ellipse {
        cx: fx(376),
        cy: fx(192),
        rx: fx(26),
        ry: fx(10),
    },
    Ellipse {
        cx: fx(-96),
        cy: fx(194),
        rx: fx(20),
        ry: fx(7),
    },
];

/// The lighthouse.
pub const LIGHT: (Fx, Fx) = (fx(138), fx(76));
/// The church.
pub const CHURCH: (Fx, Fx) = (fx(171), fx(89));

/// Skerries as (x, y, width).
pub const SKERRIES: [(Fx, Fx, Fx); 14] = [
    (fx(262), fx(128), fx(8)),
    (fx(-60), fx(60), fx(8)),
    (fx(334), fx(122), fx(9)),
    (fx(-90), fx(120), fx(10)),
    (fx(400), fx(40), fx(8)),
    (fx(96), fx(198), fx(9)),
    (fx(20), fx(190), fx(8)),
    (fx(260), fx(196), fx(10)),
    (fx(-112), fx(46), fx(7)),
    (fx(276), fx(20), fx(8)),
    (fx(0), fx(112), fx(8)),
    (fx(272), fx(96), fx(6)),
    (fx(176), fx(196), fx(7)),
    (fx(-10), fx(64), fx(8)),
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
    (fx(98), fx(72)),
    (fx(104), fx(68)),
    (fx(110), fx(67)),
    (fx(116), fx(66)),
    (fx(123), fx(65)),
    (fx(130), fx(64)),
    (fx(140), fx(64)),
    (fx(148), fx(65)),
    (fx(156), fx(66)),
    (fx(164), fx(67)),
    (fx(170), fx(71)),
    (fx(178), fx(71)),
    (fx(183), fx(68)),
    (fx(189), fx(70)),
    (fx(195), fx(72)),
    (fx(200), fx(74)),
    (fx(192), fx(76)),
    (fx(184), fx(74)),
    (fx(177), fx(73)),
    (fx(87), fx(80)),
    (fx(92), fx(78)),
    (fx(96), fx(82)),
    (fx(82), fx(84)),
    (fx(118), fx(72)),
    (fx(124), fx(70)),
    (fx(154), fx(71)),
    (fx(160), fx(73)),
    (fx(129), fx(68)),
    (fx(168), fx(76)),
    (fx(114), fx(78)),
    (fx(108), fx(80)),
    (fx(164), fx(80)),
    (fx(324), fx(95)),
    (fx(331), fx(93)),
    (fx(340), fx(95)),
    (fx(347), fx(98)),
    (fx(368), fx(189)),
    (fx(376), fx(187)),
    (fx(384), fx(189)),
    (fx(360), fx(193)),
    (fx(392), fx(192)),
    (fx(-102), fx(192)),
    (fx(-94), fx(191)),
    (fx(-88), fx(194)),
    (fx(-68), fx(98)),
    (fx(-56), fx(97)),
];

/// Street lamps as (x, y).
pub const LAMPS: [(Fx, Fx); 9] = [
    (fx(36), fx(75)),
    (fx(72), fx(75)),
    (fx(157), fx(112)),
    (fx(110), fx(111)),
    (fx(157), fx(106)),
    (fx(238), fx(75)),
    (fx(156), fx(99)),
    (fx(106), fx(97)),
    (fx(132), fx(98)),
];

/// Footpaths, each a list of (x, y) points.
pub const PATHS: [&[(Fx, Fx)]; 4] = [
    &[
        (fx(138), fx(76)),
        (fx(134), fx(85)),
        (fx(128), fx(89)),
        (fx(118), fx(94)),
        (fx(108), fx(96)),
        (fx(98), fx(92)),
        (fx(87), fx(88)),
    ],
    &[
        (fx(134), fx(85)),
        (fx(144), fx(89)),
        (fx(153), fx(94)),
        (fx(162), fx(97)),
    ],
    &[
        (fx(162), fx(97)),
        (fx(174), fx(94)),
        (fx(184), fx(90)),
        (fx(194), fx(86)),
    ],
    &[(fx(138), fx(76)), (fx(147), fx(79))],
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
        x: fx(96),
        y: fx(80),
        w: fx(7),
        wall: WHITE,
    },
    House {
        x: fx(108),
        y: fx(92),
        w: fx(8),
        wall: RED,
    },
    House {
        x: fx(117),
        y: fx(91),
        w: fx(7),
        wall: OCHRE,
    },
    House {
        x: fx(125),
        y: fx(92),
        w: fx(8),
        wall: BLUE,
    },
    House {
        x: fx(134),
        y: fx(91),
        w: fx(7),
        wall: DARK_RED,
    },
    House {
        x: fx(142),
        y: fx(92),
        w: fx(8),
        wall: WHITE,
    },
    House {
        x: fx(152),
        y: fx(91),
        w: fx(7),
        wall: GREEN,
    },
    House {
        x: fx(156),
        y: fx(94),
        w: fx(8),
        wall: RED,
    },
    House {
        x: fx(112),
        y: fx(98),
        w: fx(11),
        wall: DARK_RED,
    },
    House {
        x: fx(140),
        y: fx(97),
        w: fx(11),
        wall: OCHRE,
    },
    House {
        x: fx(96),
        y: fx(93),
        w: fx(7),
        wall: BLUE,
    },
    House {
        x: fx(99),
        y: fx(98),
        w: fx(8),
        wall: OCHRE,
    },
    House {
        x: fx(87),
        y: fx(89),
        w: fx(7),
        wall: RED,
    },
    House {
        x: fx(162),
        y: fx(101),
        w: fx(9),
        wall: DARK_RED,
    },
    House {
        x: fx(174),
        y: fx(99),
        w: fx(7),
        wall: OCHRE,
    },
    House {
        x: fx(182),
        y: fx(95),
        w: fx(8),
        wall: BLUE,
    },
    House {
        x: fx(184),
        y: fx(87),
        w: fx(7),
        wall: RED,
    },
    House {
        x: fx(330),
        y: fx(104),
        w: fx(7),
        wall: RED,
    },
    House {
        x: fx(374),
        y: fx(195),
        w: fx(7),
        wall: OCHRE,
    },
];
