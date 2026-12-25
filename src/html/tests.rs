use super::*;
use crate::store::Status;
use crate::testing::{Fixture, TestRepository};

#[test]
fn text_from_commits_cannot_become_markup() {
    let fixture = Fixture::with_steps(&["pass"]);
    let commit = fixture.commit_file("<script>alert(1)</script> & \"more\"");
    let record = fixture.pipeline().test_commit(&commit).unwrap();
    assert_eq!(record.status, Status::Passed);
    let logs = vec!["</pre><img src=x>\u{1b}[2J".to_owned()];
    let page = page(&[ReportedRun { record, logs }], &[]);
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;more&quot;"));
    assert!(page.contains("&lt;/pre&gt;&lt;img src=x&gt;\u{fffd}[2J"));
    assert!(!page.contains("<script") && !page.contains("<img"));
}

#[test]
fn only_older_reports_are_replaced() {
    let directory = TestRepository::new();
    let path = directory.path().join("report.html");
    write(&path, &page(&[], &[])).unwrap();
    write(&path, &page(&[], &[])).unwrap();
    directory.write("report.html", "<html>mine</html>");
    assert!(write(&path, "new").unwrap_err().to_string().contains("not a touchstone-ci report"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "<html>mine</html>");
}
