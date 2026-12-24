//! Which paths of a project a model may see. The workspace tool and a file
//! named in a prompt follow the same list.
use std::path::{Component, Path};

/// A path below the project without a name that holds credentials.
pub fn allowed(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|c| match c {
            Component::CurDir => true,
            Component::Normal(name) => {
                let Some(name) = name.to_str() else {
                    return false;
                };
                let lower = name.to_ascii_lowercase();
                !name.chars().any(char::is_control) && !denied(&lower)
            }
            _ => false,
        })
}

fn denied(lower: &str) -> bool {
    let service_account = lower.starts_with("service-account") && lower.ends_with(".json");
    matches!(
        lower,
        ".git"
            | ".ssh"
            | ".gnupg"
            | ".netrc"
            | ".npmrc"
            | ".pypirc"
            | "credentials"
            | "secret"
            | "secrets"
            | "id_rsa"
            | "id_ed25519"
            | ".aws"
            | ".kube"
            | ".docker"
            | ".git-credentials"
            | ".htpasswd"
            | "id_ecdsa"
            | "id_dsa"
            | "id_rsa.pub"
            | "id_ed25519.pub"
            | "kubeconfig"
            | "terraform.tfvars"
    ) || lower.starts_with(".env")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
        || lower.ends_with(".jks")
        || lower.ends_with(".kdbx")
        || lower.ends_with(".keystore")
        || lower.ends_with(".tfstate")
        || lower.ends_with(".tfstate.backup")
        || lower.ends_with(".tfvars")
        || service_account
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_denies_credentials_and_admits_project_files() {
        for denied in [
            ".aws",
            ".kube",
            ".docker",
            ".git-credentials",
            ".htpasswd",
            "id_ecdsa",
            "id_dsa",
            "id_rsa.pub",
            "id_ed25519.pub",
            "kubeconfig",
            "terraform.tfvars",
            ".aws/credentials",
            ".AWS/credentials",
            "deploy/prod.tfstate",
            "certs/app.p12",
            "certs/app.pfx",
            "certs/app.jks",
            "Certs/App.P12",
            "keys/service-account-prod.json",
            "service-account.json",
            "vault/master.kdbx",
            "certs/signer.keystore",
            "state/backend.tfstate.backup",
            "env/prod.tfvars",
        ] {
            assert!(!allowed(Path::new(denied)), "{denied}");
        }
        for admitted in [
            "src/main.rs",
            "Cargo.toml",
            "README.md",
            ".spec",
            "docs/env.md",
        ] {
            assert!(allowed(Path::new(admitted)), "{admitted}");
        }
    }
}
