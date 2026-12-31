//! The project's page (docs/index.html) shows some of the protocol's messages.

#[test]
fn the_messages_on_the_page_are_those_of_the_protocol() {
    // On Windows git may have given them other line endings.
    let [page, proto] = [include_str!("../docs/index.html"), include_str!("../proto/convoke.proto")].map(|s| s.replace('\r', ""));
    let shown: Vec<&str> = page.split("<details").skip(1).collect();
    assert!(!shown.is_empty());
    for part in shown {
        let (name, message) = (between(part, "<summary><code>", "</code>"), text(between(part, "<pre>", "</pre>")));
        assert!(message.starts_with(&format!("message {name} {{\n")) && message.ends_with("\n}"), "not the whole of {name}:\n{message}");
        assert!(proto.contains(&format!("\n{message}\n")), "convoke.proto has no such message:\n{message}");
    }
}
fn between<'a>(s: &'a str, from: &str, to: &str) -> &'a str {
    let found = s.split_once(from).and_then(|(_, s)| s.split_once(to));
    found.unwrap_or_else(|| panic!("no {from} up to {to} in: {s}")).0
}
/// What a browser shows of it. Comments are in <i>.
fn text(html: &str) -> String {
    html.replace("<i>", "").replace("</i>", "").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}
