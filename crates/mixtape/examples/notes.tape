// Structs, enums, match and closures: judging a few note hits.

struct Hit {
    lane: int,
    // How far off the press was, in milliseconds (negative = early).
    offset: float,
}

enum Rating {
    Sick,
    Good,
    Bad,
    Miss,
}

impl Rating {
    fn of(offset: float) -> Rating {
        let off = offset.abs();
        if off <= 45.0 {
            Rating::Sick
        } else if off <= 90.0 {
            Rating::Good
        } else if off <= 135.0 {
            Rating::Bad
        } else {
            Rating::Miss
        }
    }

    fn score(&self) -> int {
        match self {
            Rating::Sick => 350,
            Rating::Good => 200,
            Rating::Bad => 100,
            Rating::Miss => -10,
        }
    }
}

fn main() {
    let hits = [
        Hit { lane: 0, offset: 12.0 },
        Hit { lane: 1, offset: -70.5 },
        Hit { lane: 3, offset: 160.0 },
        Hit { lane: 2, offset: 101.0 },
    ];

    let mut total = 0;
    for hit in hits {
        let rating = Rating::of(hit.offset);
        total += rating.score();
        print("lane {hit.lane}: {rating} ({hit.offset} ms)");
    }
    print("score: {total}");

    // Closures and list methods.
    let early = hits.filter(|h| h.offset < 0.0).len();
    let lanes = hits.map(|h| h.lane);
    print("{early} early hit(s), lanes {lanes}");
}
