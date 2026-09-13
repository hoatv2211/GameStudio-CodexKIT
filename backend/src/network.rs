use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointKind {
    Https,
    LoopbackHttp,
    LoopbackHttps,
}

pub fn validate_endpoint(input: &str) -> Result<(Url, EndpointKind), String> {
    let url =
        Url::parse(input).map_err(|_| "Endpoint must be an absolute HTTP(S) URL.".to_string())?;
    if authority_has_userinfo(input) || !url.username().is_empty() || url.password().is_some() {
        return Err("Endpoint must not contain user information.".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("Endpoint must not contain a query or fragment.".into());
    }
    if url.host_str().is_none() {
        return Err("Endpoint must include a host.".into());
    }

    let kind = match url.scheme() {
        "https" => {
            if is_loopback_host(&url) {
                EndpointKind::LoopbackHttps
            } else {
                EndpointKind::Https
            }
        }
        "http" => {
            if !is_loopback_host(&url) {
                return Err(
                    "Plain HTTP is restricted to localhost or an explicit loopback IP.".to_string(),
                );
            }
            EndpointKind::LoopbackHttp
        }
        _ => {
            return Err(
                "Only HTTPS and localhost or explicit loopback HTTP endpoints are allowed.".into(),
            )
        }
    };

    Ok((url, kind))
}

fn authority_has_userinfo(input: &str) -> bool {
    input
        .split_once("://")
        .and_then(|(_, rest)| rest.split('/').next())
        .is_some_and(|authority| authority.contains('@'))
}

pub fn is_loopback_host(url: &Url) -> bool {
    url.host()
        .map(|host| match host {
            url::Host::Ipv4(value) => value.is_loopback(),
            url::Host::Ipv6(value) => value.is_loopback(),
            url::Host::Domain(value) => value.eq_ignore_ascii_case("localhost"),
        })
        .unwrap_or(false)
}
