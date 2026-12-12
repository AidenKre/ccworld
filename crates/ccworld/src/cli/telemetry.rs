//! Parses what follows `telemetry`: `serve` and its one flag, `--port` (docs/decisions/0121).
//!
//! Must not know: the collector, the network, or where the file is kept.

use crate::claude::telemetry::DEFAULT_PORT;

/// Reads `serve [--port N]` and gives the port to listen on. The error is a plain reason,
/// ready to show beside the usage text.
pub fn parse_telemetry(rest: &[String]) -> Result<u16, String> {
    let Some((word, flags)) = rest.split_first() else {
        return Err("'telemetry' needs 'serve'".to_string());
    };
    if word != "serve" {
        return Err(format!("unknown argument '{word}' for 'telemetry'"));
    }
    match flags {
        [] => Ok(DEFAULT_PORT),
        [flag, value] if flag == "--port" => port(value),
        [flag] if flag == "--port" => Err("--port needs a number".to_string()),
        [flag, _, extra, ..] if flag == "--port" => Err(unknown(extra)),
        [other, ..] => Err(unknown(other)),
    }
}

/// The reason for an argument `serve` has no use for.
fn unknown(arg: &str) -> String {
    format!("unknown argument '{arg}' for 'telemetry serve'")
}

/// A port from 1 to 65535: 0 would ask the system to choose one, which no setting could name.
fn port(text: &str) -> Result<u16, String> {
    match text.parse::<u16>() {
        Ok(n) if n >= 1 => Ok(n),
        _ => Err(format!(
            "--port needs a whole number from 1 to 65535, got '{text}'"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_PORT, parse_telemetry};

    fn p(args: &[&str]) -> Result<u16, String> {
        let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        parse_telemetry(&owned)
    }

    #[test]
    fn serve_listens_on_the_default_port_or_the_one_given() {
        assert_eq!(DEFAULT_PORT, 4318);
        assert_eq!(p(&["serve"]), Ok(4318));
        assert_eq!(p(&["serve", "--port", "4400"]), Ok(4400));
        assert_eq!(p(&["serve", "--port", "1"]), Ok(1));
        assert_eq!(p(&["serve", "--port", "65535"]), Ok(65535));
    }

    #[test]
    fn a_missing_word_a_bad_port_or_an_extra_argument_is_refused() {
        assert_eq!(p(&[]), Err("'telemetry' needs 'serve'".to_string()));
        assert!(p(&["stop"]).unwrap_err().contains("'stop'"));
        assert!(
            p(&["serve", "--port"])
                .unwrap_err()
                .contains("needs a number")
        );
        for bad in ["0", "65536", "-1", "x", ""] {
            let reason = p(&["serve", "--port", bad]).unwrap_err();
            assert!(reason.contains("1 to 65535"), "{bad}: {reason}");
        }
        assert!(p(&["serve", "extra"]).unwrap_err().contains("'extra'"));
        assert!(
            p(&["serve", "--port", "1", "extra"])
                .unwrap_err()
                .contains("'extra'")
        );
        assert!(
            p(&["serve", "--other", "1"])
                .unwrap_err()
                .contains("'--other'")
        );
    }
}
