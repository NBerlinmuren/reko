#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if matches!(args.get(1).map(String::as_str), Some("script" | "scripts")) {
        std::process::exit(reko_lib::script_cli(&args[2..]));
    }
    if args.get(1).map(String::as_str) == Some("--install-model") {
        if let Err(e) = reko_lib::install_model_cli(args.get(2).map(String::as_str).unwrap_or("")) {
            eprintln!("install failed: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--gate-test") {
        if let Err(e) = reko_lib::gate_test(args.get(2).map(String::as_str).unwrap_or("")) {
            eprintln!("gate test failed: {e:#}");
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--ai") {
        if let (Some(task), Some(file)) = (args.get(2), args.get(3)) {
            if let Err(e) = reko_lib::ai_cli(task, file, args.get(4).cloned()) {
                eprintln!("ai failed: {e:#}");
            }
        } else {
            eprintln!("usage: reko --ai <task> <file> [model]");
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--import-test") {
        match args.get(2).map(|p| reko_lib::import_test(p)) {
            Some(Ok(out)) => println!("{out}"),
            Some(Err(e)) => eprintln!("import failed: {e:#}"),
            None => eprintln!("usage: reko --import-test <file>"),
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--mic-test") {
        if let Err(e) = reko_lib::mic_test(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(5)) {
            eprintln!("mic test failed: {e:#}");
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--voice-test") {
        if let Err(e) = reko_lib::voice_test(&args[2..]) {
            eprintln!("voice test failed: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "linux")]
    {
        // Native Wayland does not let apps keep a window above others, which a
        // prompter needs. XWayland does, so run the UI there unless asked not to.
        if std::env::var_os("REKO_NATIVE_WAYLAND").is_none() {
            std::env::set_var("GDK_BACKEND", "x11");
        }
        // Avoids blank webviews on hybrid Intel/NVIDIA laptops.
        if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    reko_lib::run()
}
