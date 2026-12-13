use std::sync::mpsc::sync_channel;
use std::thread;

fn main() {
    let (tx1, rx) = sync_channel::<i64>(64);
    let tx2 = tx1.clone();

    let p1 = thread::spawn(move || {
        for i in 1..=200_000i64 {
            tx1.send(i).unwrap();
        }
    });
    let p2 = thread::spawn(move || {
        for i in 1..=200_000i64 {
            tx2.send(i).unwrap();
        }
    });

    let mut total: i64 = 0;
    for v in rx {
        total += v;
    }
    p1.join().unwrap();
    p2.join().unwrap();
    println!("{total}");
}
