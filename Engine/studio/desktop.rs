use std::error::Error;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::run_return::EventLoopExtRunReturn,
    window::{Fullscreen, WindowBuilder},
};
use wry::WebViewBuilder;

enum Command {
    Close,
    Fullscreen,
}

pub(super) fn run(url: String) -> Result<(), Box<dyn Error>> {
    let mut events = EventLoopBuilder::<Command>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Fryit Studio · Massacre")
        .with_inner_size(LogicalSize::new(1360., 860.))
        .with_min_inner_size(LogicalSize::new(900., 610.))
        .build(&events)?;
    let proxy = events.create_proxy();
    let builder = WebViewBuilder::new()
        .with_url(&url)
        .with_navigation_handler(move |target| target == url)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |message| {
            let cmd = match message.body().as_str() {
                "ready" => {
                    println!("Fryit Studio · редактор готов");
                    return;
                }
                "close" => Command::Close,
                "fullscreen" => Command::Fullscreen,
                _ => return,
            };
            let _ = proxy.send_event(cmd);
        });

    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("Недоступен контейнер GTK")?)?
    };

    let close_proxy = events.create_proxy();
    window.set_focus();
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let proxy = close_proxy.clone();
                // Closing during initial load should still work before the editor is ready.
                if view
                    .evaluate_script_with_callback(
                        "window.studioCanClose?.() ?? true",
                        move |result| {
                            if result == "true" {
                                let _ = proxy.send_event(Command::Close);
                            }
                        },
                    )
                    .is_err()
                {
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Command::Close) => *flow = ControlFlow::Exit,
            Event::UserEvent(Command::Fullscreen) => {
                let mode = window
                    .fullscreen()
                    .is_none()
                    .then_some(Fullscreen::Borderless(None));
                window.set_fullscreen(mode);
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let expanded = window.fullscreen().is_some();
                let _ = view.evaluate_script(&format!("window.studioFullscreen?.({expanded})"));
            }
            _ => {}
        }
    });
    Ok(())
}
