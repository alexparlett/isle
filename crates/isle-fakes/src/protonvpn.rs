//! A fake `protonvpn`: a script answering as CLI 1.1.2 does from files the test changes,
//! logging each call's arguments. Its connect and disconnect bring a tunnel up and down in
//! the fake NetworkManager on the system bus, as Proton's own client does.

use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

/// Where the fake's account stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    SignedIn,
    /// Signed in on this machine, refused by Proton with a 401.
    Lapsed,
    SignedOut,
}

pub struct ProtonVpn {
    pub program: PathBuf,
    dir: PathBuf,
}

const SCRIPT: &str = r#"#!/bin/sh
dir="$(dirname "$0")"
echo "$*" >> "$dir/calls"
sleep "$(cat "$dir/delay" 2>/dev/null || echo 0)"
account="$(cat "$dir/account")"
session="$(cat "$dir/session")"
nm() {
  dbus-send --system --print-reply --dest=org.freedesktop.NetworkManager \
    /org/freedesktop/NetworkManager io.isle.Fake.NetworkManager.Tunnel \
    string:"$1" boolean:"$2" >/dev/null 2>&1
}
need() {
  if [ -z "$account" ]; then
    echo "Error: Authentication required.Please sign in with 'protonvpn signin' before connecting." >&2; exit 2
  fi
  if [ "$session" = lapsed ]; then
    echo "Server list is outdated, updating... This may take a moment."
    echo "Error: [HTTP/401, 401] Invalid access token" >&2; exit 1
  fi
}
country_of() { grep -h "^$1|" "$dir/countries" | head -1 | cut -d'|' -f2; }
first_city() { head -1 "$dir/cities-$1" 2>/dev/null; }
case "$1" in
  info) echo "Account: '${account:-None}'" ;;
  signin) cat "$dir/signin-as" > "$dir/account"; echo ok > "$dir/session"
          echo "Successfully signed in as '$(cat "$dir/account")'" ;;
  signout) : > "$dir/account"; : > "$dir/connected"; nm "" false
           echo "You have been successfully signed out." ;;
  countries)
    need
    printf 'Country         Code\n--------------  ------\n'
    while IFS='|' read -r code name; do printf '%-16s%s\n' "$name" "$code"; done < "$dir/countries" ;;
  cities)
    need
    printf 'City        Features\n----------  ----------\n'
    while read -r city; do printf '%-12s%s\n' "$city" ""; done < "$dir/cities-$3" ;;
  config)
    case "$2" in
      list)
        need
        printf '\nCurrent configuration\nSetting                  Value\n-----------------------  -------\n'
        while IFS='|' read -r key value; do printf '%-25s%s\n' "$key" "$value"; done < "$dir/config"
        printf "\nUse 'protonvpn config set <setting> <value>' to change settings.\n" ;;
      set)
        need
        grep -v "^$3|" "$dir/config" > "$dir/config.new"; echo "$3|$4" >> "$dir/config.new"
        mv "$dir/config.new" "$dir/config"
        echo "Setting '$3' changed to '$4'." ;;
    esac ;;
  status)
    if [ ! -s "$dir/connected" ]; then echo "Status: Disconnected"; exit 0; fi
    need
    IFS='|' read -r server location < "$dir/connected"
    printf 'Status: Connected\nServer: %s in %s\nLoad: 23%%\nProtocol: wireguard\n' "$server" "$location" ;;
  connect)
    need
    if [ -s "$dir/refuse" ]; then cat "$dir/refuse" >&2; exit 1; fi
    code="$(head -1 "$dir/countries" | cut -d'|' -f1)"; city=""
    case "$2" in
      --country) code="$3" ;;
      --city) city="$3"; for f in "$dir"/cities-*; do grep -qx "$3" "$f" && code="${f##*-}"; done ;;
    esac
    [ -n "$city" ] || city="$(first_city "$code")"
    server="$code#12"; location="$city, $(country_of "$code")"
    echo "$server|$location" > "$dir/connected"
    nm "ProtonVPN $server" true
    echo "Connected to $server in $location. "; echo "Your new IP address is 192.0.2.44." ;;
  disconnect) : > "$dir/connected"; nm "" false; echo "Disconnected." ;;
  *) echo "Error: No such command '$1'." >&2; exit 2 ;;
esac
"#;

impl ProtonVpn {
    /// Writes the fake into `dir` in `session`, with `countries` (code and name, each with its
    /// cities) and every option off but VPN Accelerator.
    pub fn write(dir: &Path, session: Session, countries: &[(&str, &str, &[&str])]) -> Self {
        std::fs::create_dir_all(dir).unwrap();
        let program = dir.join("protonvpn");
        std::fs::write(&program, SCRIPT).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let list: String = countries
            .iter()
            .map(|(c, n, _)| format!("{c}|{n}\n"))
            .collect();
        std::fs::write(dir.join("countries"), list).unwrap();
        for (code, _, cities) in countries {
            let lines: String = cities.iter().map(|c| format!("{c}\n")).collect();
            std::fs::write(dir.join(format!("cities-{code}")), lines).unwrap();
        }
        std::fs::write(
            dir.join("config"),
            "netshield|off\nkill-switch|off\nport-forwarding|off\ncustom-dns|off\nvpn-accelerator|on\nmoderate-nat|off\nipv6|off\nanonymous-crash-reports|off\n",
        )
        .unwrap();
        std::fs::write(dir.join("connected"), "").unwrap();
        std::fs::write(dir.join("refuse"), "").unwrap();
        std::fs::write(dir.join("signin-as"), "alex@proton.example").unwrap();
        let fake = ProtonVpn {
            program,
            dir: dir.to_owned(),
        };
        fake.set(session);
        fake
    }

    pub fn set(&self, session: Session) {
        let (account, word) = match session {
            Session::SignedIn => ("alex@proton.example", "ok"),
            Session::Lapsed => ("alex@proton.example", "lapsed"),
            Session::SignedOut => ("", "ok"),
        };
        std::fs::write(self.dir.join("account"), account).unwrap();
        std::fs::write(self.dir.join("session"), word).unwrap();
    }

    /// Every call answers `seconds` late.
    pub fn slow(&self, seconds: f32) {
        std::fs::write(self.dir.join("delay"), seconds.to_string()).unwrap();
    }

    /// A connect fails with `error` on its stderr; empty to connect again.
    pub fn refuse(&self, error: &str) {
        std::fs::write(self.dir.join("refuse"), error).unwrap();
    }

    /// An option's value as `config set` left it.
    pub fn setting(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join("config"))
            .ok()?
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{key}|")).map(str::to_owned))
    }

    /// Connected by the tool itself, outside Isle: `status` names `server` in `location`.
    pub fn connected(&self, server: &str, location: &str) {
        std::fs::write(self.dir.join("connected"), format!("{server}|{location}\n")).unwrap();
    }

    /// Each call's arguments, in order.
    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}
