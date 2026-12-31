//! MiniLang parser and compiler. Repeat blocks are expanded within fixed limits.
use crate::machine::*;
pub struct Script {
    pub bytes: Program,
    pub names: Vec<String>,
}
type Op = (u8, u8);
type Tokens<'a> = std::iter::Peekable<std::vec::IntoIter<(usize, &'a str)>>;

fn take<'a>(it: &mut Tokens<'a>, line: usize) -> Result<&'a str, String> {
    it.next()
        .map(|t| t.1)
        .ok_or_else(|| format!("Line {line} · incomplete instruction or missing closing brace"))
}
fn number(it: &mut Tokens, line: usize, max: u8) -> Result<u8, String> {
    take(it, line)?
        .parse::<u8>()
        .ok()
        .filter(|v| (1..=max).contains(v))
        .ok_or_else(|| format!("Line {line} · expected a number from 1 to {max}"))
}
fn brace(it: &mut Tokens, line: usize) -> Result<(), String> {
    if take(it, line)? != "{" {
        return Err(format!("Line {line} · expected an opening brace"));
    }
    Ok(())
}
fn block(it: &mut Tokens, depth: u8, start: usize) -> Result<Vec<Op>, String> {
    if depth > 4 {
        return Err(format!("Line {start} · at most four nested repeats"));
    }
    let mut body = Vec::new();
    while let Some((line, word)) = it.next() {
        if word == "}" {
            if body.is_empty() {
                return Err(format!("Line {line} · empty block"));
            }
            return Ok(body);
        }
        let (chunk,repeats)=match word {
            "repeat"=>{let r=number(it,line,47)?;brace(it,line)?;(block(it,depth+1,line)?,r)}
            "run"=>(vec![(RUN,1)],number(it,line,47)?),
            "alloc"=>(vec![(ALLOC,number(it,line,64)?)],1),
            "free"=>(vec![(FREE,number(it,line,64)?)],1),
            "sleep"=>(vec![(SLEEP,number(it,line,255)?)],1),
            "lock"=>(vec![(LOCK,number(it,line,4)?)],1),
            "unlock"=>(vec![(UNLOCK,number(it,line,4)?)],1),
            "panic"=>(vec![(PANIC,number(it,line,255)?)],1),
            _=>return Err(format!("Line {line} · unknown instruction. Try run, alloc, free, lock, unlock, sleep, panic or repeat."))
        };
        if body.len() + chunk.len() * repeats as usize >= SLOTS {
            return Err(format!(
                "Line {line} · a task can contain at most 47 expanded instructions"
            ));
        }
        for _ in 0..repeats {
            body.extend_from_slice(&chunk)
        }
    }
    Err(format!("Line {start} · missing closing brace"))
}
pub fn compile(src: &str) -> Result<Script, String> {
    if src.len() > 8192 {
        return Err("Maximum script size is 8192 bytes".into());
    }
    let stripped = src
        .lines()
        .map(|s| {
            s.split('#')
                .next()
                .unwrap_or("")
                .replace('{', " { ")
                .replace('}', " } ")
        })
        .collect::<Vec<_>>();
    let mut it = stripped
        .iter()
        .enumerate()
        .flat_map(|(i, s)| s.split_whitespace().map(move |w| (i + 1, w)))
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();
    let mut bytes = [0; SIZE];
    bytes[..4].copy_from_slice(b"M12!");
    let mut names: Vec<String> = Vec::new();
    while let Some((line, word)) = it.next() {
        if names.len() >= TASKS {
            return Err(format!("Line {line} · at most four tasks"));
        }
        if word != "task" {
            return Err(format!("Line {line} · start with task NAME {{ ... }}"));
        }
        let name = take(&mut it, line)?;
        if name.len() > 20
            || !name.as_bytes()[0].is_ascii_alphabetic()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || names.iter().any(|n| n == name)
        {
            return Err(format!("Line {line} · use a unique task name of up to 20 letters, digits and underscores, starting with a letter"));
        }
        brace(&mut it, line)?;
        let mut ops = block(&mut it, 0, line)?;
        ops.push((END, 0));
        let offset = 4 + names.len() * SLOTS * 2;
        for (i, (op, n)) in ops.into_iter().enumerate() {
            bytes[offset + 2 * i] = op;
            bytes[offset + 2 * i + 1] = n;
        }
        names.push(name.into());
    }
    if names.is_empty() {
        return Err("Write at least one task".into());
    }
    Ok(Script { bytes, names })
}
struct Ram([u8; PAGES]);
impl Memory for Ram {
    fn page(&mut self, i: usize, before: u8, after: u8) -> bool {
        if self.0[i] != before {
            return false;
        }
        self.0[i] = after;
        true
    }
}
pub fn simulate(code: &Program) -> Vec<Event> {
    let mut events = Vec::new();
    execute(code, Ram([0; PAGES]), |event| events.push(event));
    events
}
