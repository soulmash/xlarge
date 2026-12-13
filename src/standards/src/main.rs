//! `just standards` (spec 161). Compares the pin file with saved pages and
//! writes a review when one is due. It does not move a pin and it does not
//! open a socket.

fn main() {
    let mut pins = None;
    let mut pages = None;
    let mut reviews = None;
    let mut day = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let Some(value) = args.next() else {
            eprintln!("standards: {flag} needs a value");
            std::process::exit(1);
        };
        match flag.as_str() {
            "--pins" => pins = Some(value),
            "--pages" => pages = Some(value),
            "--reviews" => reviews = Some(value),
            "--day" => day = Some(value),
            _ => {
                eprintln!("standards: {flag} is not a flag this watch reads");
                std::process::exit(1);
            }
        }
    }
    let (Some(pins), Some(pages), Some(reviews), Some(day)) = (pins, pages, reviews, day) else {
        eprintln!("standards: needs --pins, --pages, --reviews and --day");
        std::process::exit(1);
    };
    match xlarge_standards::watch(
        std::path::Path::new(&pins),
        std::path::Path::new(&pages),
        std::path::Path::new(&reviews),
        &day,
    ) {
        Ok(reports) => {
            for report in reports {
                let opened = if report.opened { " opened" } else { "" };
                println!("{} {}{opened}", report.id, report.kind.as_str());
            }
        }
        Err(error) => {
            eprintln!("standards: {error}");
            std::process::exit(1);
        }
    }
}
