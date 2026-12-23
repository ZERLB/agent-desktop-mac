use agent_desktop_core::{AppError, Point, commands::element_at::ElementAtPoint};
use clap::Parser;
use serde::Deserialize;

use super::point::parse_xy;

fn default_max_depth() -> u8 {
    10
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ElementAtArgs {
    #[command(flatten)]
    #[serde(flatten)]
    pub scope: super::WindowScope,
    #[arg(
        long,
        required_unless_present = "window_xy",
        conflicts_with = "window_xy",
        help = "Screen coordinates as x,y; write a negative value with = (--xy=-100,50)"
    )]
    #[serde(default)]
    pub xy: Option<String>,
    #[arg(
        long,
        help = "Point from the window's top-left corner as x,y; a pixel of its screenshot divided by scale_factor"
    )]
    #[serde(default)]
    pub window_xy: Option<String>,
    #[arg(long, default_value = "10", help = "Maximum tree depth (default 10)")]
    #[serde(default = "default_max_depth")]
    pub max_depth: u8,
    #[arg(
        long = "timeout-ms",
        value_name = "MS",
        help = "Snapshot and hit-test deadline in milliseconds (default 3000)"
    )]
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

impl ElementAtArgs {
    /// The point the command probes: `--xy` on the screen, or `--window-xy` from
    /// the corner of the window it reads.
    pub(crate) fn point(&self) -> Result<ElementAtPoint, AppError> {
        let parse = |xy: &str| parse_xy(xy).map(|(x, y)| Point { x, y });
        match (&self.xy, &self.window_xy) {
            (Some(xy), None) => parse(xy).map(ElementAtPoint::Screen),
            (None, Some(window_xy)) => parse(window_xy).map(ElementAtPoint::Window),
            _ => Err(AppError::invalid_input(
                "element-at needs either --xy or --window-xy",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    /// `element-at` reaches the CLI, the batch `args` object and the read-only
    /// classification MCP admission reads. All three must accept the same
    /// arguments, including the `=` form a negative point needs.
    #[test]
    fn element_at_parses_in_the_cli_and_batch_and_stays_read_only() {
        let cli = crate::cli::Cli::try_parse_from([
            "agent-desktop",
            "element-at",
            "--xy=-100,50",
            "--app",
            "TextEdit",
            "--window-id",
            "w-20011",
            "--max-depth",
            "4",
            "--timeout-ms",
            "37",
        ])
        .expect("a negative point with a window scope and a deadline parses");
        let Some(parsed) = cli.command else {
            panic!("element-at")
        };
        assert!(!parsed.is_mutating(), "element-at only reads");
        let crate::cli::Commands::ElementAt(args) = parsed else {
            panic!("element-at")
        };
        assert_eq!(args.xy.as_deref(), Some("-100,50"));
        assert_eq!(args.scope.app.as_deref(), Some("TextEdit"));
        assert_eq!(args.scope.window_id.as_deref(), Some("w-20011"));
        assert_eq!(args.max_depth, 4);
        assert_eq!(args.timeout_ms, Some(37));

        let cli = crate::cli::Cli::try_parse_from(["agent-desktop", "element-at", "--xy", "10,20"])
            .expect("a point inside the screen parses without =");
        let Some(crate::cli::Commands::ElementAt(args)) = cli.command else {
            panic!("element-at")
        };
        assert_eq!(args.xy.as_deref(), Some("10,20"));
        assert_eq!(args.max_depth, 10);
        assert_eq!(args.timeout_ms, None);

        let batch =
            crate::batch::parse_command(agent_desktop_core::commands::batch::BatchCommand {
                command: "element-at".into(),
                session: None,
                args: serde_json::json!({"xy":"10,20"}),
            })
            .expect("the batch entry parses");
        assert!(!batch.is_mutating(), "element-at only reads in batch too");
        let crate::cli::Commands::ElementAt(args) = batch else {
            panic!("batch element-at is the same command")
        };
        assert_eq!(args.xy.as_deref(), Some("10,20"));
        assert_eq!(args.max_depth, 10);

        assert_eq!(
            crate::command_policy::command_access(&["element-at".to_string()]),
            crate::command_policy::CommandAccess::ReadOnly,
            "a read-only server keeps serving element-at"
        );
    }

    /// A point read off a window's screenshot is one of that window, and the
    /// command takes exactly one point.
    #[test]
    fn element_at_takes_a_window_point_or_a_screen_point_but_not_both() {
        let parse = |args: &[&str]| {
            crate::cli::Cli::try_parse_from([&["agent-desktop", "element-at"], args].concat())
        };
        let cli = parse(&["--window-id", "w-4", "--window-xy", "12,30"]).expect("a window point");
        let Some(crate::cli::Commands::ElementAt(args)) = cli.command else {
            panic!("element-at")
        };
        assert!(matches!(
            args.point().expect("the point parses"),
            super::ElementAtPoint::Window(point) if (point.x, point.y) == (12.0, 30.0)
        ));
        assert!(parse(&["--xy", "1,2", "--window-xy", "1,2"]).is_err());
        assert!(parse(&["--app", "TextEdit"]).is_err());

        for args in [
            serde_json::json!({}),
            serde_json::json!({"xy": "1,2", "window_xy": "1,2"}),
        ] {
            let parsed: super::ElementAtArgs =
                serde_json::from_value(args).expect("the batch shape decodes");
            assert_eq!(
                parsed.point().expect_err("one point").code(),
                "INVALID_ARGS"
            );
        }
    }
}
