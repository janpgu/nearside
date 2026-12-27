// Re-exec this test as the receiver so Windows exercises real anonymous pipes
// without opening a network listener or requiring a Bluetooth adapter.
use nearside::runtime::ReceiverProcess;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::Command,
    sync::mpsc,
    time::Duration,
};

fn receiver(marker: &Path) {
    assert_eq!(env::args().skip(3).collect::<Vec<_>>(), ["-pin", "stdin"]);
    let mut pipe = io::stdin().lock();
    let mut pin = [0; 5];
    pipe.read_exact(&mut pin).unwrap();
    assert!(pin[..4].iter().all(u8::is_ascii_digit));
    assert_ne!(&pin[..4], b"0000");
    assert_eq!(pin[4], b'\n');
    let mut volume = [0; 3];
    pipe.read_exact(&mut volume).unwrap();
    assert_eq!(volume, [100, 0, 42]);

    let mut out = io::stdout().lock();
    out.write_all(&[7; 32]).unwrap();
    out.write_all(&5u32.to_le_bytes()).unwrap();
    out.write_all(&[0, 0, 0, 1, 0x65]).unwrap();
    out.flush().unwrap();
    assert_eq!(pipe.read(&mut [0]).unwrap(), 0);
    fs::write(marker, b"stopped").unwrap();
}

fn main() {
    if env::args().nth(1).as_deref() == Some("--receiver") {
        return receiver(Path::new(&env::args_os().nth(2).unwrap()));
    }
    let marker = env::temp_dir().join(format!("Nearside EOF {}", getrandom::u64().unwrap()));
    let mut command = Command::new(env::current_exe().unwrap());
    command.arg("--receiver").arg(&marker);
    let mut process = ReceiverProcess::start(&mut command).unwrap();
    assert!(process.volume(101).is_err());
    for volume in [100, 0, 42] {
        process.volume(volume).unwrap();
    }
    let video = process.video.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(video.next_frame());
    });
    let frame = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(frame, [0, 0, 0, 1, 0x65]);
    assert_eq!(process.video.sender(), Some(&[7; 32]));
    process.check().unwrap();
    drop(process);
    assert_eq!(fs::read(&marker).unwrap(), b"stopped");
    fs::remove_file(marker).unwrap();
}
