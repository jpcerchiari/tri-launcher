//! Contas Microsoft: login por código, renovação e troca.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use reqwest::{
    Method, RequestBuilder, Response, StatusCode,
    multipart::{Form, Part},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{Error, Result, files, install::blocking, launch::Session};

const SCOPE: &str = "XboxLive.signin offline_access";

/// Endereços dos serviços; os testes trocam por um servidor local.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub microsoft: String,
    pub xbox: String,
    pub xsts: String,
    pub minecraft: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            microsoft: "https://login.microsoftonline.com/consumers/oauth2/v2.0".into(),
            xbox: "https://user.auth.xboxlive.com".into(),
            xsts: "https://xsts.auth.xboxlive.com".into(),
            minecraft: "https://api.minecraftservices.com".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub uuid: String,
    pub username: String,
    #[serde(default)]
    pub xuid: String,
}

/// O que vai para o disco. Os tokens ficam só no chaveiro.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountList {
    pub accounts: Vec<Account>,
    pub active: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Tokens {
    refresh: String,
    access: String,
    expires_at: u64,
}

/// Código que a pessoa digita no site da Microsoft.
#[derive(Clone, Deserialize)]
pub struct DeviceCode {
    device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    expires_in: u64,
    interval: u64,
}

pub struct Accounts {
    client: reqwest::Client,
    client_id: Option<String>,
    endpoints: Endpoints,
    path: PathBuf,
}

impl Accounts {
    pub fn new(
        client: reqwest::Client,
        client_id: Option<String>,
        endpoints: Endpoints,
        path: PathBuf,
    ) -> Self {
        Self {
            client,
            client_id: client_id.filter(|id| !id.is_empty()),
            endpoints,
            path,
        }
    }

    pub fn can_login(&self) -> bool {
        self.client_id.is_some()
    }

    pub fn list(&self) -> Result<AccountList> {
        files::read_or_default(&self.path)
    }

    pub fn set_active(&self, uuid: &str) -> Result<()> {
        let mut list = self.list()?;
        if list.accounts.iter().any(|account| account.uuid == uuid) {
            list.active = Some(uuid.to_owned());
            files::write_json(&self.path, &list)?;
        }
        Ok(())
    }

    pub async fn remove(&self, uuid: &str) -> Result<()> {
        delete_tokens(uuid).await?;
        let mut list = self.list()?;
        list.accounts.retain(|account| account.uuid != uuid);
        if list.active.as_deref() == Some(uuid) {
            list.active = list.accounts.first().map(|account| account.uuid.clone());
        }
        files::write_json(&self.path, &list)
    }

    pub async fn start_login(&self) -> Result<DeviceCode> {
        let response = self
            .client
            .post(format!("{}/devicecode", self.endpoints.microsoft))
            .form(&[("client_id", self.client_id()?), ("scope", SCOPE)])
            .send()
            .await?;
        let status = response.status();
        let body = response.bytes().await?;
        if !status.is_success() {
            return Err(oauth_error(&body));
        }
        read("Microsoft", &body)
    }

    /// Espera a pessoa confirmar o código e guarda a conta.
    pub async fn finish_login(&self, code: &DeviceCode) -> Result<Account> {
        let started = now();
        let mut interval = code.interval.max(1);
        let microsoft = loop {
            tokio::time::sleep(Duration::from_secs(interval)).await;
            if now() > started + code.expires_in {
                return Err(Error::LoginExpired);
            }
            let result = self
                .microsoft_token(&[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", &code.device_code),
                ])
                .await;
            match result {
                Err(Error::LoginRefused(reason)) if reason == "authorization_pending" => {}
                Err(Error::LoginRefused(reason)) if reason == "slow_down" => interval += 5,
                Err(Error::LoginRefused(reason)) if reason == "expired_token" => {
                    return Err(Error::LoginExpired);
                }
                Err(Error::Http(_)) => {}
                other => break other?,
            }
        };
        let (account, tokens) = self.minecraft_login(microsoft).await?;
        save_tokens(&account.uuid, &tokens).await?;
        let mut list = self.list()?;
        list.accounts.retain(|other| other.uuid != account.uuid);
        list.accounts.push(account.clone());
        list.active = Some(account.uuid.clone());
        files::write_json(&self.path, &list)?;
        Ok(account)
    }

    /// Sessão da conta ativa, renovada se estiver perto de vencer.
    pub async fn session(&self) -> Result<Option<Session>> {
        let list = self.list()?;
        let Some(account) = list
            .accounts
            .iter()
            .find(|account| Some(&account.uuid) == list.active.as_ref())
        else {
            return Ok(None);
        };
        let mut account = account.clone();
        let mut tokens = load_tokens(&account.uuid).await?;
        if tokens.expires_at < now() + 600 {
            match self.refresh(&tokens.refresh).await {
                Ok((fresh, new_tokens)) => {
                    save_tokens(&fresh.uuid, &new_tokens).await?;
                    if fresh != account {
                        let mut list = self.list()?;
                        for saved in &mut list.accounts {
                            if saved.uuid == fresh.uuid {
                                saved.clone_from(&fresh);
                            }
                        }
                        files::write_json(&self.path, &list)?;
                    }
                    account = fresh;
                    tokens = new_tokens;
                }
                // Sem internet ou com o serviço fora do ar, o token antigo
                // ainda abre mundos locais.
                Err(Error::Http(_) | Error::Json { .. }) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Some(Session {
            username: account.username,
            uuid: account.uuid,
            access_token: tokens.access,
            xuid: account.xuid,
        }))
    }

    /// Troca a skin da conta ativa e devolve o ID dela.
    pub async fn upload_skin(&self, png: Vec<u8>, slim: bool) -> Result<String> {
        let file = Part::bytes(png)
            .file_name("skin.png")
            .mime_str("image/png")?;
        let form = Form::new()
            .text("variant", if slim { "slim" } else { "classic" })
            .part("file", file);
        let (uuid, _) = self
            .profile(Method::POST, "/skins", |request| request.multipart(form))
            .await?;
        Ok(uuid)
    }

    /// Capas que a conta ativa possui.
    pub async fn capes(&self) -> Result<Vec<Cape>> {
        let (_, body) = self.profile(Method::GET, "", |request| request).await?;
        Ok(read::<Capes>("Minecraft", &body)?.capes)
    }

    /// Troca ou, com `None`, tira a capa. Devolve o ID da conta.
    pub async fn wear_cape(&self, cape: Option<&str>) -> Result<String> {
        let method = if cape.is_some() {
            Method::PUT
        } else {
            Method::DELETE
        };
        let (uuid, _) = self
            .profile(method, "/capes/active", |request| match cape {
                Some(id) => request.json(&json!({ "capeId": id })),
                None => request,
            })
            .await?;
        Ok(uuid)
    }

    /// Pedido ao perfil da conta ativa no Minecraft.
    async fn profile(
        &self,
        method: Method,
        path: &str,
        fill: impl FnOnce(RequestBuilder) -> RequestBuilder,
    ) -> Result<(String, Vec<u8>)> {
        let session = self.session().await?.ok_or(Error::SessionExpired)?;
        let url = format!("{}/minecraft/profile{path}", self.endpoints.minecraft);
        let request = self
            .client
            .request(method, url)
            .bearer_auth(&session.access_token);
        let response = fill(request).send().await?;
        match response.status() {
            StatusCode::UNAUTHORIZED => Err(Error::SessionExpired),
            StatusCode::TOO_MANY_REQUESTS => Err(Error::TooManyRequests),
            StatusCode::BAD_REQUEST if path == "/skins" => Err(Error::BadSkin),
            _ => Ok((
                session.uuid,
                response.error_for_status()?.bytes().await?.to_vec(),
            )),
        }
    }

    async fn refresh(&self, refresh_token: &str) -> Result<(Account, Tokens)> {
        let microsoft = self
            .microsoft_token(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("scope", SCOPE),
            ])
            .await
            .map_err(|e| match e {
                Error::LoginRefused(reason) if reason == "invalid_grant" => Error::SessionExpired,
                other => other,
            })?;
        self.minecraft_login(microsoft).await
    }

    fn client_id(&self) -> Result<&str> {
        self.client_id.as_deref().ok_or(Error::LoginUnavailable)
    }

    async fn microsoft_token(&self, fields: &[(&str, &str)]) -> Result<MicrosoftToken> {
        let mut form = vec![("client_id", self.client_id()?)];
        form.extend_from_slice(fields);
        let response = self
            .client
            .post(format!("{}/token", self.endpoints.microsoft))
            .form(&form)
            .send()
            .await?;
        let response = available(response)?;
        let status = response.status();
        let body = response.bytes().await?;
        if status.is_success() {
            read("Microsoft", &body)
        } else {
            Err(oauth_error(&body))
        }
    }

    async fn minecraft_login(&self, microsoft: MicrosoftToken) -> Result<(Account, Tokens)> {
        let user: XboxToken = self
            .post(
                "Xbox",
                format!("{}/user/authenticate", self.endpoints.xbox),
                &json!({
                    "Properties": {
                        "AuthMethod": "RPS",
                        "SiteName": "user.auth.xboxlive.com",
                        "RpsTicket": format!("d={}", microsoft.access_token),
                    },
                    "RelyingParty": "http://auth.xboxlive.com",
                    "TokenType": "JWT",
                }),
            )
            .await?;
        let xsts: XboxToken = self
            .post(
                "Xbox",
                format!("{}/xsts/authorize", self.endpoints.xsts),
                &json!({
                    "Properties": { "SandboxId": "RETAIL", "UserTokens": [user.token] },
                    "RelyingParty": "rp://api.minecraftservices.com/",
                    "TokenType": "JWT",
                }),
            )
            .await?;
        let claims = xsts
            .display_claims
            .xui
            .first()
            .ok_or_else(|| Error::LoginRefused("resposta incompleta do Xbox".into()))?;
        let minecraft: MinecraftToken = self
            .post(
                "Minecraft",
                format!(
                    "{}/authentication/login_with_xbox",
                    self.endpoints.minecraft
                ),
                &json!({ "identityToken": format!("XBL3.0 x={};{}", claims.uhs, xsts.token) }),
            )
            .await?;

        let response = self
            .client
            .get(format!("{}/minecraft/profile", self.endpoints.minecraft))
            .bearer_auth(&minecraft.access_token)
            .send()
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Err(Error::NoGame);
        }
        let profile: Profile = read("Minecraft", &response.error_for_status()?.bytes().await?)?;
        Ok((
            Account {
                uuid: profile.id,
                username: profile.name,
                xuid: claims.xid.clone().unwrap_or_default(),
            },
            Tokens {
                refresh: microsoft.refresh_token,
                access: minecraft.access_token,
                expires_at: now() + minecraft.expires_in,
            },
        ))
    }

    async fn post<T: DeserializeOwned>(
        &self,
        origin: &str,
        url: String,
        body: &Value,
    ) -> Result<T> {
        let response = available(self.client.post(url).json(body).send().await?)?;
        let status = response.status();
        let bytes = response.bytes().await?;
        if status.is_success() {
            return read(origin, &bytes);
        }
        let details: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        let reason = match details["XErr"].as_u64() {
            Some(2_148_916_233) => "esta conta Microsoft não possui um perfil Xbox".to_owned(),
            Some(2_148_916_235) => "o Xbox não está disponível no país desta conta".to_owned(),
            Some(2_148_916_238) => {
                "contas de menores precisam estar em um grupo familiar da Microsoft".to_owned()
            }
            Some(code) => format!("erro {code} do Xbox"),
            None if status == StatusCode::FORBIDDEN && origin == "Minecraft" => {
                "o acesso do launcher à API do Minecraft aguarda aprovação da Microsoft".to_owned()
            }
            None => format!("{origin} respondeu {status}"),
        };
        Err(Error::LoginRefused(reason))
    }
}

#[derive(Deserialize)]
struct MicrosoftToken {
    access_token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxToken {
    token: String,
    display_claims: Claims,
}

#[derive(Deserialize)]
struct Claims {
    xui: Vec<Claim>,
}

#[derive(Deserialize)]
struct Claim {
    uhs: String,
    xid: Option<String>,
}

#[derive(Deserialize)]
struct MinecraftToken {
    access_token: String,
    expires_in: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cape {
    pub id: String,
    #[serde(default)]
    pub alias: String,
    pub url: String,
    #[serde(default)]
    state: String,
}

impl Cape {
    pub fn active(&self) -> bool {
        self.state == "ACTIVE"
    }
}

#[derive(Deserialize)]
struct Capes {
    #[serde(default)]
    capes: Vec<Cape>,
}

#[derive(Deserialize)]
struct Profile {
    id: String,
    name: String,
}

fn read<T: DeserializeOwned>(origin: &str, body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|source| Error::Json {
        origin: origin.to_owned(),
        source,
    })
}

/// Um serviço fora do ar não recusou o login.
fn available(response: Response) -> Result<Response> {
    let status = response.status();
    if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
        return Ok(response.error_for_status()?);
    }
    Ok(response)
}

fn oauth_error(body: &[u8]) -> Error {
    let details: Value = serde_json::from_slice(body).unwrap_or_default();
    Error::LoginRefused(
        details["error"]
            .as_str()
            .unwrap_or("desconhecido")
            .to_owned(),
    )
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn entry(uuid: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("tri-launcher", uuid)?)
}

async fn save_tokens(uuid: &str, tokens: &Tokens) -> Result<()> {
    let uuid = uuid.to_owned();
    let secret = serde_json::to_string(tokens).expect("tokens sempre viram JSON");
    blocking(move || Ok(entry(&uuid)?.set_password(&secret)?)).await
}

async fn load_tokens(uuid: &str) -> Result<Tokens> {
    let uuid = uuid.to_owned();
    blocking(move || match entry(&uuid)?.get_password() {
        Ok(secret) => serde_json::from_str(&secret).map_err(|_| Error::SessionExpired),
        Err(keyring::Error::NoEntry) => Err(Error::SessionExpired),
        Err(e) => Err(e.into()),
    })
    .await
}

async fn delete_tokens(uuid: &str) -> Result<()> {
    let uuid = uuid.to_owned();
    blocking(move || match entry(&uuid)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    static POLLS: AtomicU32 = AtomicU32::new(0);

    fn answer(request: &str) -> (u16, Value) {
        let path = request.split_whitespace().nth(1).unwrap_or_default();
        match path {
            "/fora/token" => (503, json!("indisponível")),
            "/devicecode" => (
                200,
                json!({"device_code":"d","user_code":"ABCD","verification_uri":"https://microsoft.com/link","expires_in":60,"interval":1}),
            ),
            "/token" if request.contains("grant_type=refresh_token") => {
                (200, json!({"access_token":"ms2","refresh_token":"r2"}))
            }
            "/token" if POLLS.fetch_add(1, Ordering::SeqCst) == 0 => {
                (400, json!({"error":"authorization_pending"}))
            }
            "/token" => (200, json!({"access_token":"ms","refresh_token":"r1"})),
            "/user/authenticate" | "/xsts/authorize" => (
                200,
                json!({"Token":"x","DisplayClaims":{"xui":[{"uhs":"h","xid":"7"}]}}),
            ),
            "/authentication/login_with_xbox" => {
                assert!(request.contains("XBL3.0 x=h;x"));
                (200, json!({"access_token":"mc","expires_in":0}))
            }
            "/minecraft/profile/skins" => {
                assert!(request.contains("name=\"variant\"\r\n\r\nslim"));
                assert!(request.contains("filename=\"skin.png\""));
                (200, json!({}))
            }
            "/minecraft/profile/capes/active" => {
                assert!(request.starts_with("DELETE") || request.ends_with(r#"{"capeId":"c1"}"#));
                (200, json!({}))
            }
            "/minecraft/profile" => (
                200,
                json!({"id":"uuid-1","name":"Jogador","capes":[
                    {"id":"c1","state":"ACTIVE","url":"http://x","alias":"Migrator"},
                    {"id":"c2","state":"INACTIVE","url":"http://y","alias":"Vanilla"},
                ]}),
            ),
            other => panic!("pedido inesperado: {other}"),
        }
    }

    async fn serve() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = String::new();
                let mut buffer = [0; 4096];
                loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    request.push_str(&String::from_utf8_lossy(&buffer[..n]));
                    let Some((head, body)) = request.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .to_lowercase()
                        .split("content-length: ")
                        .nth(1)
                        .and_then(|rest| rest.lines().next()?.parse::<usize>().ok())
                        .unwrap_or(0);
                    if n == 0 || body.len() >= length {
                        break;
                    }
                }
                let (status, body) = answer(&request);
                let body = body.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        url
    }

    #[tokio::test]
    async fn login_refresh_and_logout() {
        keyring::set_default_credential_builder(Box::new(memory::Builder));
        let dir = tempfile::tempdir().unwrap();
        let url = serve().await;
        let endpoints = Endpoints {
            microsoft: url.clone(),
            xbox: url.clone(),
            xsts: url.clone(),
            minecraft: url.clone(),
        };
        let path = dir.path().join("accounts.json");
        let accounts = Accounts::new(
            reqwest::Client::new(),
            Some("app".into()),
            endpoints,
            path.clone(),
        );

        let code = accounts.start_login().await.unwrap();
        assert_eq!(code.user_code, "ABCD");
        let account = accounts.finish_login(&code).await.unwrap();
        assert_eq!(account.username, "Jogador");
        assert!(!std::fs::read_to_string(&path).unwrap().contains("mc"));

        let uuid = accounts.upload_skin(b"png".to_vec(), true).await.unwrap();
        assert_eq!(uuid, account.uuid);
        let capes = accounts.capes().await.unwrap();
        let active: Vec<_> = capes
            .iter()
            .map(|cape| (cape.alias.as_str(), cape.active()))
            .collect();
        assert_eq!(active, [("Migrator", true), ("Vanilla", false)]);
        accounts.wear_cape(Some("c1")).await.unwrap();
        accounts.wear_cape(None).await.unwrap();

        // O token já nasce vencido, então a sessão precisa ser renovada.
        let session = accounts.session().await.unwrap().unwrap();
        assert_eq!(
            (session.access_token.as_str(), session.xuid.as_str()),
            ("mc", "7")
        );
        assert_eq!(load_tokens("uuid-1").await.unwrap().refresh, "r2");

        // Com a Microsoft fora do ar ou sem internet, a sessão antiga serve.
        for microsoft in [format!("{url}/fora"), "http://127.0.0.1:1".into()] {
            let endpoints = Endpoints {
                microsoft,
                ..accounts.endpoints.clone()
            };
            let away = Accounts::new(
                reqwest::Client::new(),
                Some("app".into()),
                endpoints,
                path.clone(),
            );
            assert_eq!(away.session().await.unwrap().unwrap().access_token, "mc");
        }

        accounts.remove("uuid-1").await.unwrap();
        assert!(accounts.session().await.unwrap().is_none());
        assert!(load_tokens("uuid-1").await.is_err());
    }

    #[tokio::test]
    async fn login_needs_an_app_registration() {
        let accounts = Accounts::new(
            reqwest::Client::new(),
            Some(String::new()),
            Endpoints::default(),
            "x".into(),
        );
        assert!(matches!(
            accounts.start_login().await,
            Err(Error::LoginUnavailable)
        ));
    }

    /// Chaveiro em memória que, ao contrário do de teste do `keyring`, mantém
    /// os segredos entre uma entrada e outra.
    mod memory {
        use keyring::credential::{Credential, CredentialApi, CredentialBuilderApi};
        use std::{any::Any, collections::HashMap, sync::Mutex};

        static SECRETS: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);

        #[derive(Debug)]
        pub struct Builder;

        #[derive(Debug)]
        struct Item(String);

        impl CredentialBuilderApi for Builder {
            fn build(
                &self,
                _target: Option<&str>,
                _service: &str,
                user: &str,
            ) -> keyring::Result<Box<Credential>> {
                Ok(Box::new(Item(user.to_owned())))
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
        }

        impl CredentialApi for Item {
            fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
                let mut all = SECRETS.lock().unwrap();
                all.get_or_insert_default()
                    .insert(self.0.clone(), secret.to_owned());
                Ok(())
            }
            fn get_secret(&self) -> keyring::Result<Vec<u8>> {
                let mut all = SECRETS.lock().unwrap();
                all.get_or_insert_default()
                    .get(&self.0)
                    .cloned()
                    .ok_or(keyring::Error::NoEntry)
            }
            fn set_password(&self, password: &str) -> keyring::Result<()> {
                self.set_secret(password.as_bytes())
            }
            fn get_password(&self) -> keyring::Result<String> {
                Ok(String::from_utf8(self.get_secret()?).unwrap())
            }
            fn delete_credential(&self) -> keyring::Result<()> {
                let mut all = SECRETS.lock().unwrap();
                all.get_or_insert_default()
                    .remove(&self.0)
                    .map(|_| ())
                    .ok_or(keyring::Error::NoEntry)
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
        }
    }
}
