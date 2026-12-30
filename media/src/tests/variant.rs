//! La variante consomme le programme terminé, y compris les titres et les
//! raccords. Les lecteurs, les proxies et le mixeur gardent leur grille source.
use super::*;
use gm_core::{Action, Controller, Framing};

fn check_size(path: &Path, width: u32, height: u32) -> Result<(), String> {
    let info = probe::inspect(fs::File::open(path).unwrap(), true, &RUNNING)?;
    let stream = info["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == "video")
        .unwrap();
    assert_eq!(stream["width"], width);
    assert_eq!(stream["height"], height);
    Ok(())
}

#[test]
fn vertical_program_reopens_after_source_edit_and_exports_exact_pixels_and_pcm()
-> Result<(), String> {
    let dir = Temp::new();
    let mut editor = Controller::new(reduced(Project::multitrack()))?;
    let title = editor.project().titles[0].id;
    const PORTRAIT: Action = Action::SelectVariant(Some([90, 160]));
    editor.apply(PORTRAIT)?;
    editor.apply(Action::SetFraming(
        25,
        Framing {
            x: 0.,
            y: 0.,
            zoom: 1.,
        },
    ))?;
    editor.apply(Action::SetFraming(
        75,
        Framing {
            x: 1.,
            y: 1.,
            zoom: 2.,
        },
    ))?;
    let mut monitor = Renderer::new();
    let old = editor.project();
    let before = monitor.render(old, &old.plan(50)?)?;
    editor.apply(Action::SelectVariant(None))?;
    editor.apply(Action::Text(title, "II".into()))?;
    let main = editor.project().clone();
    editor.apply(PORTRAIT)?;
    let bytes = serde_json::to_vec(editor.project()).unwrap();
    let p: Project = serde_json::from_slice(&bytes).unwrap();
    p.validate()?;
    assert_eq!(
        p.plan(50)?.output.unwrap().pose,
        Framing {
            x: 0.5,
            y: 0.5,
            zoom: 1.5
        }
    );

    let mut expected = Vec::new();
    let mut sound = Vec::new();
    let range = 45..56;
    for frame in range.clone() {
        let plan = p.plan(frame)?;
        let original = main.plan(frame)?;
        let complete = monitor.render(&main, &original)?;
        let actual = monitor.render(&p, &plan)?;
        assert!(
            actual == gm_composite::output(&plan, complete)?,
            "titres avant cadrage à {frame}"
        );
        if frame == 50 {
            assert!(
                actual != before,
                "la modification du titre doit être visible"
            );
        }
        expected.extend(actual);
        let pcm = monitor.audio(&main, &original)?;
        assert_eq!(pcm, monitor.audio(&p, &plan)?);
        sound.extend(pcm.iter().flat_map(|x| x.to_le_bytes()));
    }
    assert!(sound.iter().any(|&b| b != 0));
    let path = dir.0.join("vertical.mkv");
    export(&p, range, &path, &RUNNING, |_| {})?;
    // Même nombre d'octets pour les deux orientations. Contrôler aussi les
    // dimensions inscrites dans le fichier, indépendamment du flux brut.
    check_size(&path, 90, 160)?;
    assert!(
        decode(
            &path,
            &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"]
        ) == expected
    );
    assert!(decode(&path, &["-map", "0:a", "-f", "s16le"]) == sound);
    Ok(())
}

#[test]
fn imported_proxy_stays_in_source_space_until_the_last_pass() -> Result<(), String> {
    let dir = Temp::new();
    let mut p = reduced(Project::multitrack());
    attach_media(&mut p, &dir)?;
    let mut editor = Controller::new(p)?;
    editor.apply(Action::SelectVariant(Some([64, 112])))?;
    editor.apply(Action::SetFraming(
        25,
        Framing {
            x: 0.8,
            y: 0.2,
            zoom: 1.25,
        },
    ))?;
    let p = editor.project();
    let asset = &p.assets[0];
    let proxy = proxy::prepare(p, asset.id, &dir.0, &RUNNING)?;
    assert!(proxy::fresh(asset, &proxy, &p.format));
    check_size(proxy.path.as_deref().unwrap(), 160, 90)?;

    let mut work = p.clone();
    work.assets[0] = proxy.clone();
    let mut monitor = Renderer::new();
    let mut reference = Renderer::new();
    for frame in [25, 100] {
        let plan = p.plan(frame)?;
        let mut source = plan.clone();
        source.output = None;
        let base = reference.render(&work, &source)?;
        assert_eq!(base.len(), 160 * 90 * 4);
        let expected = gm_composite::output(&plan, base)?;
        let (actual, used) =
            monitor.render_with_proxies(p, &plan, std::slice::from_ref(&proxy), &RUNNING)?;
        assert!(used && actual == expected, "proxy à {frame}");
        assert_eq!(actual.len(), 64 * 112 * 4);
        if frame == 25 {
            assert!(monitor.render_proxy(asset, &proxy, &plan, &RUNNING)? == expected);
            assert_eq!(monitor.video(p, &plan)?.len(), 160 * 90 * 4);
        } else {
            assert_eq!(plan.video.len(), 3);
            assert_eq!(&monitor.audio(p, &plan)?[..2], &[8192, -8192]);
        }
    }
    drop(reference);
    drop(monitor);
    let path = dir.0.join("raccord.mkv");
    export(p, 100..101, &path, &RUNNING, |_| {})?;
    check_size(&path, 64, 112)?;
    let pixels = decode(
        &path,
        &["-map", "0:v", "-pix_fmt", "bgra", "-f", "rawvideo"],
    );
    assert!(pixels == Renderer::new().render(p, &p.plan(100)?)?);
    assert_eq!(
        &decode(&path, &["-map", "0:a", "-f", "s16le"])[..4],
        &[0, 32, 0, 224]
    );
    Ok(())
}

#[test]
fn chroma_subsampling_checks_delivery_dimensions() -> Result<(), String> {
    let mut p = compact();
    p.format.width = 159;
    let mut editor = Controller::new(p)?;
    let dir = Temp::new();
    let path = dir.0.join("sortie.mp4");
    assert!(export(editor.project(), 0..8, &path, &RUNNING, |_| {}).is_err());
    assert!(!path.exists());
    editor.apply(Action::SelectVariant(Some([64, 64])))?;
    export(editor.project(), 0..8, &path, &RUNNING, |_| {})?;
    check_size(&path, 64, 64)
}
