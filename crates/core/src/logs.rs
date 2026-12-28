//! Transforma a saída do jogo em linhas legíveis. Com a configuração oficial,
//! o log4j escreve eventos XML; o que não for evento passa direto.

use crate::launch::Session;

pub struct LogParser {
    event: Option<String>,
    token: String,
}

impl LogParser {
    /// Para saídas sem conta envolvida.
    pub fn plain() -> Self {
        Self {
            event: None,
            token: String::new(),
        }
    }

    pub fn new(session: &Session) -> Self {
        Self {
            event: None,
            token: session.access_token.clone(),
        }
    }

    /// Recebe uma linha e devolve as linhas prontas para mostrar, sem o token
    /// da conta, que versões antigas escrevem no log.
    pub fn push(&mut self, line: &str) -> Vec<String> {
        let mut lines = self.parse(line);
        if !self.token.is_empty() {
            for line in &mut lines {
                *line = line.replace(&self.token, "[token oculto]");
            }
        }
        lines
    }

    fn parse(&mut self, line: &str) -> Vec<String> {
        if let Some(event) = &mut self.event {
            event.push('\n');
            event.push_str(line);
        } else if line.trim_start().starts_with("<log4j:Event") {
            self.event = Some(line.to_owned());
        } else {
            return vec![line.to_owned()];
        }
        if !line.contains("</log4j:Event>") {
            return Vec::new();
        }
        format_event(&self.event.take().unwrap_or_default())
    }
}

fn format_event(event: &str) -> Vec<String> {
    let head = event.split('>').next().unwrap_or_default();
    let level = attribute(head, "level").unwrap_or("INFO");
    let thread = unescape(attribute(head, "thread").unwrap_or("?"));
    let message = element(event, "log4j:Message").unwrap_or_default();
    let mut lines = vec![format!("[{thread}/{level}] {message}")];
    if let Some(trace) = element(event, "log4j:Throwable") {
        lines.extend(trace.trim_end().lines().map(str::to_owned));
    }
    lines
}

fn attribute<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    let start = head.find(&format!(" {name}=\""))? + name.len() + 3;
    head[start..].split('"').next()
}

fn element(event: &str, name: &str) -> Option<String> {
    let start = event.find(&format!("<{name}>"))? + name.len() + 2;
    let end = event.rfind(&format!("</{name}>"))?;
    let inner = event.get(start..end)?.trim();
    Some(
        match inner
            .strip_prefix("<![CDATA[")
            .and_then(|text| text.strip_suffix("]]>"))
        {
            Some(text) => text.replace("]]>]]&gt;<![CDATA[", "]]>"),
            None => unescape(inner),
        },
    )
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parser() -> LogParser {
        LogParser::new(&Session {
            username: "Jogador".into(),
            uuid: "id".into(),
            access_token: "segredo".into(),
            xuid: String::new(),
        })
    }

    #[test]
    fn hides_the_account_token() {
        assert_eq!(
            parser().push("(Session ID is token:segredo:id)"),
            ["(Session ID is token:[token oculto]:id)"]
        );
    }

    #[test]
    fn joins_xml_events_and_passes_plain_lines() {
        let mut parser = parser();
        assert_eq!(parser.push("texto solto"), ["texto solto"]);
        assert!(
            parser
                .push(
                    r#"<log4j:Event logger="a" timestamp="1" level="ERROR" thread="Render thread">"#
                )
                .is_empty()
        );
        assert!(parser.push("  <log4j:Message><![CDATA[a <b>").is_empty());
        assert!(parser.push("c]]></log4j:Message>").is_empty());
        assert!(
            parser
                .push("  <log4j:Throwable><![CDATA[Erro\n\tat X\n]]></log4j:Throwable>")
                .is_empty()
        );
        assert_eq!(
            parser.push("</log4j:Event>"),
            ["[Render thread/ERROR] a <b>\nc", "Erro", "\tat X"]
        );
        assert_eq!(parser.push("depois"), ["depois"]);
    }
}
