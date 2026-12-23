//! A program that the agent starts cannot reach a sound device. The test
//! program runs itself in the place of a tool and of a vendor client, through
//! the functions that start them, and names what it reaches from there.
use super::{Result, protocol::Action, sandbox::Workspace, vendor};
use std::{
    env, fs,
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    process::{Child, Command},
};

/// The sockets of PipeWire and PulseAudio, the devices of ALSA, and the
/// folder that holds the services of a user.
fn sound() -> Vec<String> {
    let user = format!("/run/user/{}", rustix::process::getuid().as_raw());
    let mut paths = vec![
        "/run".into(),
        "/var/run".into(),
        "/dev/snd".into(),
        "/run/pipewire/pipewire-0".into(),
        format!("{user}/pipewire-0"),
        format!("{user}/pulse/native"),
    ];
    for name in ["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR"] {
        if let Ok(dir) = env::var(name) {
            paths.push(format!("{dir}/pipewire-0"));
        }
    }
    paths
}

/// Every path in the arguments that is there or takes a connection.
#[test]
#[ignore = "the tests below start it"]
fn probe() {
    for path in env::args().skip(1).filter(|word| word.starts_with('/')) {
        if UnixStream::connect(&path).is_ok() || fs::symlink_metadata(&path).is_ok() {
            println!("\nreaches {path}");
        }
    }
}

fn reached(child: Child) -> Vec<String> {
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "the probe did not run: {text}");
    text.lines()
        .filter_map(|line| line.strip_prefix("reaches "))
        .map(str::to_owned)
        .collect()
}

/// `start` gets the project, the folder of the ways out, the program and its
/// command line.
fn judge(start: impl Fn(&Path, &Path, &Path, &[String]) -> Result<Child>) {
    let dir = tempfile::Builder::new()
        .tempdir_in(env::current_dir().unwrap())
        .unwrap();
    // A socket path has room for 107 bytes.
    let (project, ways) = (dir.path().join("p"), dir.path().join("w"));
    fs::create_dir_all(project.join(".git")).unwrap();
    fs::create_dir_all(ways.join("empty")).unwrap();
    let open = project.join("open.sock");
    let _listener = UnixListener::bind(&open).unwrap();
    let open = open.to_str().unwrap().to_owned();

    let program = env::current_exe().unwrap();
    let name = concat!(module_path!(), "::probe")
        .split_once("::")
        .unwrap()
        .1;
    let mut command: Vec<String> = [
        program.to_str().unwrap(),
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
        name,
        &open,
    ]
    .map(str::to_owned)
    .into();
    command.extend(sound());

    // Outside the walls the same program reaches the folder of the services.
    let outside = Command::new(&program)
        .args(&command[1..])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let outside = reached(outside);
    assert!(outside.contains(&open) && outside.contains(&"/run".into()));

    // Inside it reaches the socket in the project, and nothing else.
    let inside = start(&project, &ways, &program, &command).unwrap();
    assert_eq!(reached(inside), [open]);
}

#[test]
#[ignore = "needs the sandbox of a machine that runs the clients"]
fn a_workspace_tool_reaches_no_sound_device() {
    let actions = [
        Action::ReadFile {
            path: "a".into(),
            offset: 1,
            limit: 1,
        },
        Action::WriteFile {
            path: "a".into(),
            content: "b".into(),
        },
    ];
    for action in actions {
        judge(|project, ways, program, command| {
            Workspace::with_tool(project, program).start(&action, ways, command[1..].to_vec())
        });
    }
}

#[test]
#[ignore = "needs the sandbox of a machine that runs the clients"]
fn a_vendor_client_reaches_no_sound_device() {
    judge(|project, ways, program, command| {
        vendor::start(project, ways, &[program.to_str().unwrap().into()], command)
    });
}
