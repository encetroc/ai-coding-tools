use serde_json::Value;
use std::process::Command;
#[test]
fn evidence() {
    let p = std::env::temp_dir().join(format!("dc-img-{}", std::process::id()));
    std::fs::create_dir(&p).unwrap();
    let check = |a: &[&str], ok: bool| {
        let o = Command::new(env!("CARGO_BIN_EXE_rig-verify"))
            .current_dir(&p)
            .args(a)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(o.status.success(), ok, "{v}");
        let h = std::path::Path::new(v["report"].as_str().unwrap());
        let html = std::fs::read_to_string(h).unwrap();
        let data: Value =
            serde_json::from_slice(&std::fs::read(h.with_file_name("results.json")).unwrap())
                .unwrap();
        assert!(
            html.contains(data["status"].as_str().unwrap())
                && html.contains("Manual acceptance pending")
        );
        assert!(
            !html.contains("<script>") && !html.contains("leaky") && !html.contains("https://")
        );
        assert_eq!(data["manual_acceptance"], "pending");
        (html, data)
    };
    let mut i = image::RgbImage::new(2, 2);
    i.save(p.join("a.png")).unwrap();
    i.put_pixel(1, 1, image::Rgb([8, 1, 1]));
    i.save(p.join("b.png")).unwrap();
    image::RgbImage::new(1, 2).save(p.join("c.png")).unwrap();
    let (h, v) = check(&["compare", "a.png", "b.png"], false);
    assert_eq!(v["steps"][0]["actual"]["ratio"], 0.25);
    assert_eq!(h.matches("data:image/png").count(), 3);
    check(&["compare", "a.png", "b.png", "--ratio", "0.25"], true);
    check(&["compare", "a.png", "b.png", "--tolerance", "8"], true);
    check(&["compare", "a.png", "b.png", "--region", "0,0,1,1"], true);
    check(&["compare", "a.png", "b.png", "--ignore", "1,1,1,1"], true);
    check(&["compare", "a.png", "b.png", "--ignore", "0,0,2,2"], false);
    let fixture = |dir: &str, names: &[(&str, &str)]| {
        let root = p.join(dir);
        std::fs::create_dir_all(&root).unwrap();
        let steps: Vec<_> = names
            .iter()
            .map(|(caption, file)| {
                std::fs::copy(p.join(file), root.join(file)).unwrap();
                serde_json::json!({"kind":"capture","actual":{"caption":caption},"image":file})
            })
            .collect();
        std::fs::write(
            root.join("results.json"),
            serde_json::json!({"schema":1,"status":"passed","steps":steps}).to_string(),
        )
        .unwrap();
    };
    fixture("base", &[("one", "a.png"), ("two", "b.png")]);
    fixture("new", &[("two", "b.png"), ("one", "b.png")]);
    let (html, data) = check(&["compare", "base", "new", "--visual"], false);
    assert_eq!(html.matches("data:image/png").count(), 6);
    assert_eq!(data["steps"][0]["actual"]["changed"], 1);
    check(
        &["compare", "base", "new", "--visual", "--tolerance", "8"],
        true,
    );
    fixture("new", &[("two", "b.png")]);
    check(&["compare", "base", "new", "--visual"], false);
    fixture("new", &[("two", "b.png"), ("two", "a.png")]);
    check(&["compare", "base", "new", "--visual"], false);
    check(&["compare", "a.png", "c.png"], false);
    check(&["compare", "absent.png", "b.png"], false);
    check(&["run", "--max-ms", "0", "--", "/bin/sleep", "0.05"], false);
    check(&["run", "--timeout", "1", "--", "/bin/sleep", "10"], false);
    let (h, _) = check(&["run", "--", "/bin/echo", "<script> token=leaky"], true);
    assert!(h.contains("&lt;script&gt;"));
    std::fs::write(p.join("plan"), r#"{"criteria":{"works":"works"}}"#).unwrap();
    check(
        &[
            "run",
            "--plan",
            "plan",
            "--criterion",
            "works",
            "--",
            "/bin/true",
        ],
        true,
    );
    std::fs::remove_dir_all(p).unwrap();
}
