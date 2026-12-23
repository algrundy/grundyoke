use preference::Posterior;
use rand::{SeedableRng, rngs::StdRng};

#[test]
fn matching_explores_more_on_a_skewed_posterior() {
    let p = Posterior {
        entries: vec![("common".into(), 3.), ("rare".into(), 1.)],
        unknown: vec![],
    };
    for matching in [false, true] {
        let mut rng = StdRng::seed_from_u64(42);
        let rare = (0..20000)
            .filter(|_| {
                let tool = if matching {
                    p.probability_match(&mut rng).unwrap()
                } else {
                    p.sample(&mut rng)
                };
                tool == "rare"
            })
            .count();
        println!("matching={matching}, rare={rare}/20000");
        // Beta(3,1) places 1/8 below 0.5. The rare category has mean 1/4.
        let expected = if matching { 5000 } else { 2500 };
        assert!(rare.abs_diff(expected) < 300);
    }
    let invalid = Posterior {
        entries: vec![("zero".into(), 0.)],
        unknown: vec![],
    };
    assert!(
        invalid
            .probability_match(&mut StdRng::seed_from_u64(42))
            .is_err()
    );
}
