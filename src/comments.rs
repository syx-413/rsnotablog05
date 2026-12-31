use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub struct Comment {
    pub page: String,
    #[serde(default)]
    name: String,
    date: String,
    content: String,
    #[serde(default)]
    reply: String,
}

#[test]
fn approved_comments_render_as_text() {
    let tera = tera::Tera::new("templates/**/*.html").unwrap();
    let comments: Vec<Comment> = serde_json::from_str(
        r#"[{"page":"abc","date":"2027-01-01","content":"<script>","reply":"谢谢"}]"#,
    )
    .unwrap();
    let mut data = tera::Context::new();
    data.insert("comments", &comments);
    data.insert("commentPage", "abc");
    data.insert("post", &serde_json::json!({"title":"Test"}));
    let html = tera.render("partials/comments.html", &data).unwrap();
    assert!(html.contains("&lt;script&gt;") && html.contains("匿名") && html.contains("谢谢"));
}
