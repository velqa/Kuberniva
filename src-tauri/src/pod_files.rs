//! Browse, download, and upload files in a running container, over the same exec channel as
//! `kubectl cp`. Paths are always passed as arguments, never put into a shell command.

use super::*;
use tokio::io::AsyncWriteExt;

const MAX_ENTRIES: usize = 5_000;
const PROGRESS_STEP: u64 = 256 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FilesRequest {
    kubeconfig_path: Option<String>,
    context: Option<String>,
    namespace: String,
    pod: String,
    container: Option<String>,
    /// Absolute path in the container.
    path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FileEntry {
    name: String,
    /// "folder", "file", "link", or "other".
    kind: &'static str,
    size: u64,
    modified: String,
    mode: String,
    link_target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransferProgress {
    transfer_id: String,
    bytes: u64,
}

#[derive(Debug, Serialize)]
pub(super) struct Downloaded {
    bytes: u64,
    /// Why part of a folder is missing from the archive.
    incomplete: Option<String>,
}

/// `tar` skips files it may not read, still finishes the archive, and exits with 1 or 2.
/// An archive without any entry starts with a zero byte, or is empty.
async fn has_entries(archive: &Path) -> bool {
    let mut first = [0_u8; 1];
    match tokio::fs::File::open(archive).await {
        Ok(mut file) => file.read_exact(&mut first).await.is_ok() && first[0] != 0,
        Err(_) => false,
    }
}

fn checked_path(path: &str) -> Result<&str, String> {
    if !path.starts_with('/') || path.contains('\0') {
        return Err("Enter a full path, starting with /".into());
    }
    Ok(path)
}

/// One line of `ls -lA`, from GNU coreutils, BusyBox, or toybox.
fn parse_entry(line: &str) -> Option<FileEntry> {
    let mode = line.split_whitespace().next()?;
    let kind = match mode.chars().next()? {
        'd' => "folder",
        '-' => "file",
        'l' => "link",
        'b' | 'c' | 'p' | 's' => "other",
        _ => return None,
    };
    if mode.len() < 10 {
        return None;
    }
    // Devices print "major, minor" where files print one size.
    let device = matches!(mode.as_bytes()[0], b'b' | b'c');
    let mut rest = line;
    let mut fields = Vec::new();
    while fields.len() < 5 + usize::from(device) {
        rest = rest.trim_start();
        let end = rest.find(char::is_whitespace)?;
        fields.push(&rest[..end]);
        rest = &rest[end..];
    }
    // The date is "Jan  2 03:04", "Jan  2  2025", or "2025-01-02 03:04".
    rest = rest.trim_start();
    let parts = if rest.as_bytes().first()?.is_ascii_digit() { 2 } else { 3 };
    let mut date = Vec::new();
    for _ in 0..parts {
        rest = rest.trim_start();
        let end = rest.find(char::is_whitespace)?;
        date.push(&rest[..end]);
        rest = &rest[end..];
    }
    // Exactly one separator: names may start with spaces.
    let name = &rest[1..];
    let (name, link_target) = match name.split_once(" -> ") {
        Some((name, target)) if kind == "link" => (name, Some(target.to_string())),
        _ => (name, None),
    };
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some(FileEntry {
        name: name.to_string(),
        kind,
        size: if device { 0 } else { fields[4].parse().unwrap_or(0) },
        modified: date.join(" "),
        mode: mode.to_string(),
        link_target,
    })
}

fn missing_tool(tool: &str) -> String {
    format!("This container has no `{tool}`, which is common for distroless images. Add a debug container from the Shell tab to look at its files.")
}

fn first_line(text: &str, fallback: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

async fn pods_for(request: &FilesRequest) -> Result<Api<Pod>, String> {
    let client = client_for(request.kubeconfig_path.clone(), request.context.clone()).await?;
    ensure_pod_exec_access(client.clone(), &request.namespace, &request.pod).await?;
    Ok(Api::namespaced(client, &request.namespace))
}

fn exec_failure(failure: &str, tool: &str) -> String {
    let lower = failure.to_ascii_lowercase();
    if lower.contains("no such file") || lower.contains("not found") || lower.contains("executable") {
        missing_tool(tool)
    } else {
        failure.to_string()
    }
}

#[tauri::command]
pub(super) async fn list_pod_files(request: FilesRequest) -> Result<Vec<FileEntry>, String> {
    let path = checked_path(&request.path)?;
    // A trailing slash follows a link to a folder instead of listing the link itself.
    let folder = format!("{}/", path.trim_end_matches('/'));
    let pods = pods_for(&request).await?;
    let argv = ["ls", "-lA", "--", &folder].map(str::to_string).to_vec();
    let outcome = run_pod_exec(&pods, &request.pod, request.container.clone(), argv, 30)
        .await
        .map_err(|error| {
            if error == EXEC_TIMEOUT {
                "Reading this folder took too long".to_string()
            } else {
                error
            }
        })?;
    if let Some(failure) = outcome.failure {
        return Err(exec_failure(&failure, "ls"));
    }
    let mut entries: Vec<FileEntry> = outcome.stdout.lines().filter_map(parse_entry).collect();
    // `ls` also fails when only some entries are unreadable; show the ones it could read.
    if entries.is_empty() && outcome.exit_code.unwrap_or(0) != 0 {
        return Err(first_line(&outcome.stderr, "This folder could not be read"));
    }
    entries.sort_by(|left, right| {
        (left.kind != "folder", left.name.to_lowercase())
            .cmp(&(right.kind != "folder", right.name.to_lowercase()))
    });
    entries.truncate(MAX_ENTRIES);
    Ok(entries)
}

/// The part of a path after the last slash, and the folder before it.
fn split_path(path: &str) -> Result<(&str, &str), String> {
    let path = checked_path(path)?.trim_end_matches('/');
    let (folder, name) = path
        .rsplit_once('/')
        .filter(|(_, name)| !name.is_empty())
        .ok_or("Choose a file or a folder inside /")?;
    Ok((if folder.is_empty() { "/" } else { folder }, name))
}

/// Streams a file, or a folder as a `.tar`, to a place the person chose. The destination
/// only appears once the whole transfer has arrived.
#[tauri::command]
pub(super) async fn download_pod_path<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    request: FilesRequest,
    folder: bool,
    destination: String,
    transfer_id: String,
) -> Result<Downloaded, String> {
    let (parent, name) = split_path(&request.path)?;
    let argv: Vec<String> = if folder {
        ["tar", "cf", "-", "-C", parent, "--", name].map(str::to_string).to_vec()
    } else {
        ["cat", "--", &request.path].map(str::to_string).to_vec()
    };
    let tool = argv[0].clone();
    let destination = PathBuf::from(destination);
    let file_name = destination
        .file_name()
        .ok_or("Choose where to save it")?
        .to_string_lossy()
        .into_owned();
    let partial = destination.with_file_name(format!(".{file_name}.{transfer_id}.part"));
    let pods = pods_for(&request).await?;
    let result = receive(&app, &pods, &request, argv, &partial, &transfer_id).await;
    let outcome = match result {
        Ok((bytes, outcome)) => match (outcome.failure, outcome.exit_code) {
            (Some(failure), _) => Err(exec_failure(&failure, &tool)),
            (None, Some(0)) => Ok(Downloaded { bytes, incomplete: None }),
            (None, Some(1 | 2)) if folder && has_entries(&partial).await => Ok(Downloaded {
                bytes,
                incomplete: Some(first_line(&outcome.stderr, "tar reported a problem")),
            }),
            // Without an exit status the connection was cut, so the file may be incomplete.
            (None, None) => Err("The connection closed before the file was complete".into()),
            _ => Err(first_line(&outcome.stderr, "The file could not be read")),
        },
        Err(error) => Err(error),
    };
    match outcome {
        Ok(downloaded) => {
            tokio::fs::rename(&partial, &destination)
                .await
                .map_err(|error| format!("Could not save {file_name}: {error}"))?;
            Ok(downloaded)
        }
        Err(error) => {
            let _ = tokio::fs::remove_file(&partial).await;
            Err(error)
        }
    }
}

async fn receive<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    pods: &Api<Pod>,
    request: &FilesRequest,
    argv: Vec<String>,
    partial: &Path,
    transfer_id: &str,
) -> Result<(u64, ExecOutcome), String> {
    let mut file = tokio::fs::File::create(partial)
        .await
        .map_err(|error| format!("Could not write there: {error}"))?;
    let mut attached = pods
        .exec(&request.pod, argv, &attach(request, false))
        .await
        .map_err(|error| error.to_string())?;
    let status = attached.take_status();
    let mut stdout = attached.stdout().ok_or("The container sent no output")?;
    let mut stderr = attached.stderr().ok_or("The container sent no output")?;
    let mut progress = Progress::new(app, transfer_id);
    let copy = async {
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            // A stalled connection must not leave a transfer hanging for ever.
            let read = tokio::time::timeout(
                std::time::Duration::from_secs(60),
                stdout.read(&mut buffer),
            )
            .await
            .map_err(|_| "The container stopped sending data".to_string())?
            .map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .await
                .map_err(|error| format!("Could not write the file: {error}"))?;
            progress.add(read as u64);
        }
        file.sync_all()
            .await
            .map_err(|error| format!("Could not finish the file: {error}"))
    };
    let mut errors = Vec::new();
    // Stops at once when the transfer fails, instead of waiting for the container to exit.
    tokio::try_join!(copy, async {
        let _ = stderr.read_to_end(&mut errors).await;
        Ok(())
    })?;
    let status = match status {
        Some(status) => status.await,
        None => None,
    };
    let (exit_code, failure) = exec_status_outcome(status.as_ref());
    Ok((
        progress.bytes,
        ExecOutcome {
            stdout: String::new(),
            stderr: String::from_utf8_lossy(&errors).into_owned(),
            exit_code,
            failure,
        },
    ))
}

fn attach(request: &FilesRequest, stdin: bool) -> AttachParams {
    let params = AttachParams::default().stdin(stdin).stdout(true).stderr(true);
    match request.container.as_deref().filter(|name| !name.is_empty()) {
        Some(container) => params.container(container),
        None => params,
    }
}

struct Progress<'a, R: tauri::Runtime> {
    app: &'a tauri::AppHandle<R>,
    transfer_id: &'a str,
    bytes: u64,
    sent: u64,
}

impl<'a, R: tauri::Runtime> Progress<'a, R> {
    fn new(app: &'a tauri::AppHandle<R>, transfer_id: &'a str) -> Self {
        Self {
            app,
            transfer_id,
            bytes: 0,
            sent: 0,
        }
    }

    fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        if self.bytes - self.sent >= PROGRESS_STEP {
            self.sent = self.bytes;
            let _ = self.app.emit(
                "kuberniva://file-transfer",
                TransferProgress {
                    transfer_id: self.transfer_id.to_string(),
                    bytes: self.bytes,
                },
            );
        }
    }
}

/// Reads exactly the announced number of bytes, so it ends by itself on clusters whose exec
/// protocol cannot signal the end of input, then reports the size it wrote.
const RECEIVE_SCRIPT: &str =
    r#"set -e; if [ "$2" = 0 ]; then : > "$1"; else head -c "$2" > "$1"; fi; wc -c < "$1""#;

/// Uploads one file into `request.path`, a folder in the container.
#[tauri::command]
pub(super) async fn upload_pod_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    request: FilesRequest,
    source: String,
    transfer_id: String,
) -> Result<u64, String> {
    let source = PathBuf::from(source);
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Choose a file to upload")?;
    let folder = checked_path(&request.path)?.trim_end_matches('/');
    let target = format!("{folder}/{name}");
    let mut file = tokio::fs::File::open(&source)
        .await
        .map_err(|error| format!("Could not read {name}: {error}"))?;
    let metadata = file.metadata().await.map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("Only files can be uploaded. Pack a folder into an archive first.".into());
    }
    let size = metadata.len();
    let pods = pods_for(&request).await?;
    let argv = ["sh", "-c", RECEIVE_SCRIPT, "sh", &target, &size.to_string()]
        .map(str::to_string)
        .to_vec();
    let mut attached = pods
        .exec(&request.pod, argv, &attach(&request, true))
        .await
        .map_err(|error| error.to_string())?;
    let status = attached.take_status();
    let mut stdin = attached.stdin().ok_or("The container accepts no input")?;
    let mut stdout = attached.stdout().ok_or("The container sent no output")?;
    let mut stderr = attached.stderr().ok_or("The container sent no output")?;
    let mut progress = Progress::new(&app, &transfer_id);
    let send = async {
        let mut buffer = vec![0_u8; 64 * 1024];
        let mut left = size;
        while left > 0 {
            let read = file.read(&mut buffer).await.map_err(|error| error.to_string())?;
            if read == 0 {
                return Err("The file became shorter while it was being uploaded".to_string());
            }
            let read = read.min(left as usize);
            // A closed pipe means the container refused; its own message explains why.
            let write = stdin.write_all(&buffer[..read]);
            match tokio::time::timeout(std::time::Duration::from_secs(60), write).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return Ok(()),
                Err(_) => return Err("The container stopped accepting data".into()),
            }
            left -= read as u64;
            progress.add(read as u64);
        }
        let _ = stdin.flush().await;
        // `stdin` stays open until the container confirms, so nothing in flight is lost.
        Ok(())
    };
    let (mut written, mut errors) = (Vec::new(), Vec::new());
    let answer = async {
        let _ = tokio::join!(
            stdout.read_to_end(&mut written),
            stderr.read_to_end(&mut errors)
        );
    };
    // Files of any size may take a while; the per-chunk limit above catches stalls.
    let mut answer = Box::pin(answer);
    tokio::select! {
        sent = send => {
            sent?;
            tokio::time::timeout(std::time::Duration::from_secs(60), &mut answer)
                .await
                .map_err(|_| "The container did not confirm the upload".to_string())?;
        }
        () = &mut answer => {}
    }
    drop(answer);
    let status = match status {
        Some(status) => status.await,
        None => None,
    };
    let (exit_code, failure) = exec_status_outcome(status.as_ref());
    if let Some(failure) = failure {
        return Err(exec_failure(&failure, "sh"));
    }
    if exit_code != Some(0) {
        let reason = String::from_utf8_lossy(&errors);
        return Err(first_line(&reason, "The file could not be written there"));
    }
    let stored: u64 = String::from_utf8_lossy(&written).trim().parse().unwrap_or(0);
    if stored != size {
        return Err(format!("Only {stored} of {size} bytes arrived in the container"));
    }
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_from_common_images_are_read() {
        let gnu = parse_entry("-rw-r--r-- 1 root root 1234 Jan  2 03:04 my file.txt").unwrap();
        assert_eq!((gnu.name.as_str(), gnu.size, gnu.kind), ("my file.txt", 1234, "file"));
        assert_eq!(gnu.modified, "Jan 2 03:04");
        let iso = parse_entry("drwxr-xr-x    2 1000     1000          4096 2025-01-02 03:04 data").unwrap();
        assert_eq!((iso.name.as_str(), iso.kind), ("data", "folder"));
        let link = parse_entry("lrwxrwxrwx 1 root root 7 Jan  2  2025 bin -> usr/bin").unwrap();
        assert_eq!((link.name.as_str(), link.link_target.as_deref()), ("bin", Some("usr/bin")));
        let device = parse_entry("crw-rw-rw- 1 root root 1, 3 Jan  2 03:04 null").unwrap();
        assert_eq!((device.name.as_str(), device.kind, device.size), ("null", "other", 0));
        let spaced = parse_entry("-rw-r--r-- 1 root root 1 Jan  2 03:04  leading").unwrap();
        assert_eq!(spaced.name, " leading");
        assert_eq!(parse_entry("total 12"), None);
        assert_eq!(parse_entry(""), None);
    }

    #[test]
    fn only_full_paths_inside_the_container_are_accepted() {
        assert_eq!(split_path("/var/log/app.log").unwrap(), ("/var/log", "app.log"));
        assert_eq!(split_path("/etc/").unwrap(), ("/", "etc"));
        assert!(split_path("/").is_err());
        assert!(split_path("etc/passwd").is_err());
    }

    /// The script a container runs, checked with this machine's own shell.
    #[tokio::test]
    async fn receiving_script_ends_without_end_of_input_and_treats_names_as_data() {
        let folder = env::temp_dir().join(format!(
            "kuberniva-files-{}",
            Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir_all(&folder).unwrap();
        for (name, content) in [("$(touch pwned) x", "hello"), ("empty", "")] {
            let target = folder.join(name);
            let mut child = TokioCommand::new("sh")
                .args(["-c", RECEIVE_SCRIPT, "sh"])
                .arg(&target)
                .arg(content.len().to_string())
                .current_dir(&folder)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(content.as_bytes()).await.unwrap();
            stdin.flush().await.unwrap();
            // stdin is still open here: the script has to finish on its own.
            let mut output = String::new();
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                child.stdout.take().unwrap().read_to_string(&mut output),
            )
            .await
            .expect("the script waits for end of input")
            .unwrap();
            assert_eq!(output.trim(), content.len().to_string());
            assert_eq!(fs::read_to_string(&target).unwrap(), content);
            drop(stdin);
        }
        assert!(!folder.join("pwned").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
