//! Golden values from the real `java.util.Random`.
//!
//! Every number below was printed by OpenJDK 25 running the same calls in the
//! same order, so this test answers one question: does this crate's generator
//! produce the identical stream? It is the only way to check a 48-bit LCG
//! without trusting the implementation to check itself.
//!
//! `java.util.Random` is specified to keep its original algorithm, so these are
//! also the numbers Java 8 produced, which is what 1.8.9 ran on.
//!
//! Regenerate with a Java program that walks each seed in this order: six
//! `nextInt()`, six `nextInt(256)`, six `nextInt(1000)`, four `nextDouble()`,
//! four `nextLong()`, four `nextFloat()`, and compare bit patterns rather than
//! decimals so nothing depends on formatting.

use rscraft_worldgen::random::JavaRandom;

struct Case {
    seed: i64,
    ints: &'static [i32],
    int256: &'static [i32],
    int1000: &'static [i32],
    doubles_bits: &'static [i64],
    longs: &'static [i64],
    floats_bits: &'static [i32],
}

const CASES: &[Case] = &[
    Case {
        seed: 0i64,
        ints: &[
            -1155484576,
            -723955400,
            1033096058,
            -1690734402,
            -1557280266,
            1327362106,
        ],
        int256: &[140, 29, 152, 200, 85, 64],
        int1000: &[473, 262, 95, 844, 84, 875],
        doubles_bits: &[
            4606653238453233287i64,
            4598624750233831718i64,
            4593812029575689500i64,
            4594449901656525476i64,
        ],
        longs: &[
            428667830982598836i64,
            -8361175665883705505i64,
            -655101936082782086i64,
            1927512926176735975i64,
        ],
        floats_bits: &[1059064215, 1049780764, 1053971424, 1014272128],
    },
    Case {
        seed: 1i64,
        ints: &[
            -1155869325,
            431529176,
            1761283695,
            1749940626,
            892128508,
            155629808,
        ],
        int256: &[85, 168, 247, 181, 1, 39],
        int1000: &[317, 263, 562, 234, 592, 262],
        doubles_bits: &[
            4606615705178443281i64,
            4600826476795762568i64,
            4599931948185200546i64,
            4598968880476942136i64,
        ],
        longs: &[
            -9103770306483490189i64,
            2139215297105423308i64,
            -4232865876030345843i64,
            -6273872167485304708i64,
        ],
        floats_bits: &[1042317888, 1061354780, 1052877746, 1059044522],
    },
    Case {
        seed: 12345i64,
        ints: &[
            1553932502,
            -2090749135,
            -287790814,
            -355989640,
            -716867186,
            161804169,
        ],
        int256: &[83, 31, 60, 9, 89, 252],
        int1000: &[390, 806, 12, 384, 787, 303],
        doubles_bits: &[
            4605100747508017126i64,
            4606687684489415830i64,
            4589390320902375272i64,
            4605473134067802439i64,
        ],
        longs: &[
            8815982370389166190i64,
            6135136337149060510i64,
            -5671795673574091253i64,
            -1545304719862780077i64,
        ],
        floats_bits: &[1051960374, 1064240660, 1035522416, 1063529014],
    },
    Case {
        seed: -1i64,
        ints: &[
            1155099827,
            1887904451,
            52699159,
            -1941176418,
            -1451336087,
            -1714570420,
        ],
        int256: &[106, 102, 211, 14, 206, 79],
        int1000: &[317, 196, 342, 250, 69, 972],
        doubles_bits: &[
            4603212975763499880i64,
            4603572586747479139i64,
            4606554127154171390i64,
            4603775109083109181i64,
        ],
        longs: &[
            4291381384867427929i64,
            3247304054509887768i64,
            -3480085076388850438i64,
            4403664655197798852i64,
        ],
        floats_bits: &[1037944168, 1060261102, 1058580135, 1051960746],
    },
    Case {
        seed: 987654321i64,
        ints: &[
            1314001072, -327325441, -778345979, 844640243, 196174297, 718889602,
        ],
        int256: &[180, 66, 2, 92, 172, 35],
        int1000: &[83, 767, 900, 546, 586, 662],
        doubles_bits: &[
            4599598129573703988i64,
            4602717090392767289i64,
            4605162119320281610i64,
            4594941727342860800i64,
        ],
        longs: &[
            8772076153521736045i64,
            7177306222125476678i64,
            -2218223635917171072i64,
            1837307241221095492i64,
        ],
        floats_bits: &[1051208950, 1049697666, 1062697504, 1057765844],
    },
    Case {
        seed: -123456789012345i64,
        ints: &[
            1420237448,
            95777618,
            -1897229184,
            1487466200,
            -50508853,
            -869003052,
        ],
        int256: &[169, 33, 250, 95, 244, 216],
        int1000: &[478, 690, 416, 243, 594, 558],
        doubles_bits: &[
            4605605207084550216i64,
            4606274825019902982i64,
            4604293840175969058i64,
            4603650259510459971i64,
        ],
        longs: &[
            -6928795620134876972i64,
            -5480509572898237760i64,
            415978821906314463i64,
            3940624295880993798i64,
        ],
        floats_bits: &[1051071070, 1052972094, 1054015396, 1060149478],
    },
];

#[test]
fn matches_java_util_random_exactly() {
    for case in CASES {
        let mut random = JavaRandom::new(case.seed);

        for (i, &expected) in case.ints.iter().enumerate() {
            assert_eq!(
                random.next_int(),
                expected,
                "seed {} nextInt #{i}",
                case.seed
            );
        }
        for (i, &expected) in case.int256.iter().enumerate() {
            assert_eq!(
                random.next_int_bound(256),
                expected,
                "seed {} nextInt(256) #{i}",
                case.seed
            );
        }
        for (i, &expected) in case.int1000.iter().enumerate() {
            assert_eq!(
                random.next_int_bound(1000),
                expected,
                "seed {} nextInt(1000) #{i}",
                case.seed
            );
        }
        for (i, &expected) in case.doubles_bits.iter().enumerate() {
            assert_eq!(
                random.next_double().to_bits() as i64,
                expected,
                "seed {} nextDouble #{i}",
                case.seed
            );
        }
        for (i, &expected) in case.longs.iter().enumerate() {
            assert_eq!(
                random.next_long(),
                expected,
                "seed {} nextLong #{i}",
                case.seed
            );
        }
        for (i, &expected) in case.floats_bits.iter().enumerate() {
            assert_eq!(
                random.next_float().to_bits() as i32,
                expected,
                "seed {} nextFloat #{i}",
                case.seed
            );
        }
    }
}

#[test]
fn the_table_itself_is_well_formed() {
    assert_eq!(CASES.len(), 6);
    for case in CASES {
        assert_eq!(case.ints.len(), 6, "seed {}", case.seed);
        assert_eq!(case.int256.len(), 6, "seed {}", case.seed);
        assert_eq!(case.int1000.len(), 6, "seed {}", case.seed);
        assert_eq!(case.doubles_bits.len(), 4, "seed {}", case.seed);
        assert_eq!(case.longs.len(), 4, "seed {}", case.seed);
        assert_eq!(case.floats_bits.len(), 4, "seed {}", case.seed);
    }
}
