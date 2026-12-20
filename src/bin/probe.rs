use mx2_check::{
    decode::{jog_delta, parse, Report},
    hid::Device,
};
use std::time::{Duration, Instant};
fn main() -> std::io::Result<()> {
    let mut device = Device::open()?;
    let b = device.seed(1)?;
    let a = device.seed(2)?;
    println!("MX2 native. Buttons: {:?}", parse(&b));
    println!("Analog: {:?}", parse(&a));
    let now = Instant::now();
    let mut counts = [0u32; 4];
    let mut timeouts = 0;
    let mut last = None;
    let mut delta = [0i64; 2];
    let mut first = None;
    while now.elapsed() < Duration::from_secs(3) {
        if let Some(b) = device.read(125)? {
            let report = parse(&b);
            if let Some(Report::Jogs(x)) = report {
                if let Some(Report::Jogs(old)) = last {
                    for i in 0..2 {
                        delta[i] += jog_delta(x[i], old[i]).abs() as i64;
                    }
                }
                last = report;
                first.get_or_insert(x);
            }
            counts[if report.is_some() { b[0] as usize } else { 0 }] += 1;
        } else {
            timeouts += 1;
        }
    }
    println!("counts unknown/buttons/analog/jogs: {counts:?}, timeouts={timeouts}, first={first:?}, last={last:?}, delta={delta:?}, frequency={:.2} Hz",counts[3] as f64/now.elapsed().as_secs_f64());
    Ok(())
}
