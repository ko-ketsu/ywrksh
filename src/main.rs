mod builtins;
mod exec;
mod expand;
mod fuzzy;
mod gentle;
mod greet;
mod guard;
mod llm;
mod navi;
mod nl;
mod parser;
mod prompt;
mod shell;
mod signal;
mod util;

fn main() {
    signal::install();
    let code = shell::Shell::new().run();
    std::process::exit(code);
}
