//! `tierline crates` over a real checkout.

mod common;

use common::{Fixture, lines};

fn package() -> Fixture {
    let fixture = Fixture::empty();
    fixture.write("Cargo.toml", "[package]\nname = \"app\"\n");
    fixture.write("src/lib.rs", "mod a;\nmod b;\n");
    fixture.write("src/a.rs", "use crate::b::B;\n");
    fixture.write("src/b.rs", "use crate::a::A;\n");
    fixture
}

#[test]
fn it_reports_and_passes_within_the_limits() {
    let fixture = package();
    let done = fixture.run(&["crates"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    assert_eq!(
        lines(&done.stdout),
        [
            "app (.): 4 src lines, 0 test binaries, 1 module cycles",
            "  cycle of 2: a, b"
        ]
    );
}

#[test]
fn a_broken_limit_exits_1_and_the_flag_wins_over_the_file() {
    let fixture = package();
    fixture.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[crates]\nmax-src-lines = 3\n",
    );
    let done = fixture.run(&["crates"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    assert!(
        lines(&done.stdout)
            .contains(&"FAIL app: 4 lines in src, limit 3: split the crate".to_owned())
    );
    let done = fixture.run(&["crates", "--max-src-lines", "4", "--json"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let row: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
    assert_eq!(row["src_lines"], 4);
    assert_eq!(row["cycle_edges"][0], "a -> b (src/a.rs)");
}

#[test]
fn a_folder_that_git_cannot_list_is_no_pass() {
    let fixture = Fixture::empty();
    std::fs::remove_dir_all(fixture.root().join(".git")).unwrap();
    let done = fixture.run(&["crates"]);
    assert_eq!(done.status.code(), Some(2), "{done:?}");
}
