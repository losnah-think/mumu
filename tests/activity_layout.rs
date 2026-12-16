use flow_intelligence::{parse, quality::audit, render};

fn check_branches(source: &str, approved: &str, rejected: &str) {
    let diagram = parse(source).unwrap();
    let svg = render(&diagram);
    let bounds = |id: &str| {
        let tag = svg.split_once(&format!("data-id=\"{id}\"")).unwrap().1;
        let attr = |key: &str| {
            let value = tag.split_once(&format!("data-{key}=\"")).unwrap().1;
            value.split('"').next().unwrap().parse::<i32>().unwrap()
        };
        (attr("x"), attr("y"), attr("rx"), attr("ry"))
    };
    let branch = |guard: &str| {
        assert!(svg.contains(&format!("data-flow-label=\"{guard}\"")));
        diagram.edges.iter().find(|e| e.label == guard).unwrap()
    };
    let yes = branch(approved);
    let no = branch(rejected);
    assert_eq!(yes.from, no.from);
    let (x, y, rx, ry) = bounds(&yes.from);
    let (ax, ay, _, ah) = bounds(&yes.to);
    let (bx, by, bw, bh) = bounds(&no.to);
    assert_eq!(
        ax, x,
        "approval should continue directly below the decision"
    );
    assert!(ay - ah > y + ry && by - bh > y + ry);
    assert!(bx - bw > x + rx, "rejection needs a separate column");
    assert!(svg.contains(&format!(" d=\"M{x} {} L{x} {}\"", y + ry, ay - ah)));

    // Check the two straight legs without depending on the corner radius.
    let side = svg
        .split_once(&format!(" d=\"M{} {y} L", x + rx))
        .unwrap()
        .1;
    let path = side.split('"').next().unwrap();
    let coords: Vec<i32> = path
        .split_whitespace()
        .map(|s| s.trim_start_matches(['L', 'Q']).parse().unwrap())
        .collect();
    assert!(coords[0] > x + rx && coords[1] == y);
    let tail = coords.last_chunk::<4>().unwrap();
    assert!(tail[0] == bx && tail[1] < by - bh);
    assert_eq!(tail[2..], [bx, by - bh]);

    let report = audit(&diagram, "showcase").unwrap();
    assert_eq!(report["passed"], true, "{report}");
}

#[test]
fn purchase_approval_stays_vertical_with_a_resubmission_loop() {
    check_branches(
        include_str!("../examples/easy/purchase.flow"),
        "승인",
        "반려",
    );
}

#[test]
fn approval_stays_vertical_when_rejection_is_declared_first() {
    check_branches(
        r#"flow "Invoice review" {
  start submit "Submit invoice"
  decision review "Approved?"
  task revise "Request changes"
  task pay "Pay invoice"
  end done "Notify submitter"
  submit -> review
  review -> revise when "Rejected"
  review -> pay when "Approved"
  revise -> done
  pay -> done
}"#,
        "Approved",
        "Rejected",
    );
}
