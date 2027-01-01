impl<'a> Eval<'_, 'a> {
    pub(super) fn generated_text(&self, value: &Val<'a>) -> Cow<'a, str> {
        self.text(value)
    }
    fn generated_field_path(&self, path: &[Seg]) -> Val<'a> {
        self.resolve(path)
    }

    fn generated_variable(&mut self, index: usize) -> Val<'a> {
        let Some(lets) = self.generated_lets else {
            return Val::Null;
        };
        if self.vars.len() < lets.len() {
            self.vars.resize(lets.len(), None);
        }
        if let Some(Some(value)) = self.vars.get(index) {
            return value.clone();
        }
        let Some(compute) = lets.get(index) else {
            return Val::Null;
        };
        let spans = self.spans.clone();
        let base = self.base;
        let value = compute(self);
        self.spans = spans;
        self.base = base;
        if let Some(slot) = self.vars.get_mut(index) {
            *slot = Some(value.clone());
        }
        value
    }

    fn generated_match(&self, name: &str, end: bool) -> Val<'a> {
        self.spans
            .iter()
            .find(|(known, _, _)| *known == name)
            .map_or(Val::Null, |(_, start, stop)| {
                Val::num(self.base + if end { *stop } else { *start })
            })
    }

    fn generated_compare(&self, op: &str, left: &Val<'a>, right: &Val<'a>) -> Val<'a> {
        let answer = match op {
            "eq" => self.same(left, right),
            "ne" => !self.same(left, right),
            _ if left.is_null() || right.is_null() => false,
            _ => {
                let (left, right) = (self.number(left), self.number(right));
                match op {
                    "lt" => left < right,
                    "le" => left <= right,
                    "gt" => left > right,
                    "ge" => left >= right,
                    _ => false,
                }
            }
        };
        Val::Bool(answer)
    }

    fn generated_in(&self, subject: &Val<'a>, members: &[Val<'static>]) -> Val<'a> {
        Val::Bool(members.iter().any(|member| self.same(subject, member)))
    }

    fn generated_binary(&mut self, op: &str, pair: (GeneratedExpr, GeneratedExpr)) -> Val<'a> {
        let (left, right) = pair;
        let a = left(self);
        let b = right(self);
        match op {
            "contains" => Val::Bool(self.generated_contains(&a, &b)),
            "starts" => Val::Bool(
                self.str_of(&a)
                    .zip(self.str_of(&b))
                    .is_some_and(|(text, prefix)| text.starts_with(prefix)),
            ),
            "sub" => {
                if a.is_null() || b.is_null() {
                    Val::Null
                } else {
                    Val::Num(self.number(&a) - self.number(&b))
                }
            }
            "index_of" => self.generated_index_of(&a, &b),
            "nth" => {
                let at = self.number(&b);
                let len = self.records.list_len(&a) as i64;
                let at = if at < 0 { len + at } else { at };
                if at < 0 {
                    Val::Null
                } else {
                    self.records.list_item(&a, at as usize)
                }
            }
            "join" => self.generated_join(&a, &b),
            "column" => {
                if a.is_null() {
                    Val::Null
                } else {
                    Val::num(self.records.column_at(
                        self.number(&a).max(0) as usize,
                        self.number(&b).max(0) as usize,
                    ))
                }
            }
            "extend_left" | "skip_right" => self.generated_shift(op == "extend_left", &a, &b),
            _ => Val::Null,
        }
    }

    fn generated_contains(&self, haystack: &Val<'a>, needle: &Val<'a>) -> bool {
        if let Val::Ancestors(leaf) = haystack {
            return self.str_of(needle).is_some_and(|text| {
                matches!(needle, Val::Str(_))
                    && self.records.ancestors(*leaf).any(|kind| kind == text)
            });
        }
        if self.records.is_list(haystack) {
            return (0..self.records.list_len(haystack))
                .any(|at| self.same(&self.records.list_item(haystack, at), needle));
        }
        self.str_of(haystack)
            .zip(self.str_of(needle))
            .is_some_and(|(text, sought)| holds(text, sought))
    }

    fn generated_index_of(&self, haystack: &Val<'a>, needle: &Val<'a>) -> Val<'a> {
        if self.records.is_list(haystack) {
            Val::Num(
                (0..self.records.list_len(haystack))
                    .find(|&at| self.same(&self.records.list_item(haystack, at), needle))
                    .map_or(-1, |at| at as i64),
            )
        } else {
            Val::Num(
                self.text(haystack)
                    .find(self.text(needle).as_ref())
                    .map_or(-1, |at| at as i64),
            )
        }
    }

    fn generated_join(&self, list: &Val<'a>, glue: &Val<'a>) -> Val<'a> {
        let glue = self.text(glue);
        let mut out = String::new();
        for at in 0..self.records.list_len(list) {
            if at > 0 {
                out.push_str(&glue);
            }
            out.push_str(&self.text(&self.records.list_item(list, at)));
        }
        Val::Str(Cow::Owned(out))
    }

    fn generated_shift(&self, left: bool, position: &Val<'a>, chars: &Val<'a>) -> Val<'a> {
        let mut at = self.number(position).max(0) as usize;
        let chars = self.text(chars);
        let bytes = self.line.as_bytes();
        if left {
            while at > self.line_start
                && bytes
                    .get(at - self.line_start - 1)
                    .is_some_and(|byte| chars.as_bytes().contains(byte))
            {
                at -= 1;
            }
        } else {
            while bytes
                .get(at.saturating_sub(self.line_start))
                .is_some_and(|byte| chars.as_bytes().contains(byte))
            {
                at += 1;
            }
        }
        Val::num(at)
    }

    fn generated_unary(&mut self, op: &str, arg: GeneratedExpr) -> Val<'a> {
        let value = arg(self);
        match op {
            "len" => match value {
                Val::Str(_) => Val::num(self.str_of(&value).map_or(0, str::len)),
                Val::Null => Val::Null,
                list => Val::num(self.records.list_len(&list)),
            },
            "trim_end" => Val::Str(match self.text(&value) {
                Cow::Borrowed(s) => Cow::Borrowed(s.trim_end_matches([' ', '\t'])),
                Cow::Owned(s) => Cow::Owned(s.trim_end_matches([' ', '\t']).to_owned()),
            }),
            "words" => Val::Str(Cow::Owned(self.text(&value).replace('_', " "))),
            "text_from" => {
                let from = self.number(&value).max(0) as usize;
                Val::Str(Cow::Borrowed(
                    self.line
                        .get(from.saturating_sub(self.line_start)..)
                        .unwrap_or("")
                        .trim_end_matches([' ', '\t']),
                ))
            }
            "json_escape" => {
                let quoted = serde_json::to_string(&*self.text(&value)).unwrap_or_default();
                Val::Str(Cow::Owned(quoted[1..quoted.len() - 1].to_owned()))
            }
            "lower" | "nfc" | "fold" | "fold_space" | "percent_decode" => {
                self.generated_text_unary(op, &value)
            }
            "attribute_line" => Val::Bool(super::lines::valid_attribute_line(&self.text(&value))),
            "quoted_list" | "plain_list" => {
                self.generated_english_list(&value, op == "quoted_list")
            }
            _ => Val::Null,
        }
    }

    fn generated_text_unary(&self, op: &str, value: &Val<'a>) -> Val<'a> {
        let text = self.text(value);
        let result = match op {
            "lower" => text.to_lowercase(),
            "nfc" => text.nfc().collect(),
            "fold" => text.nfc().default_case_fold().nfc().collect(),
            "fold_space" => fold_space_text(&text),
            "percent_decode" => percent_decode(&text).unwrap_or_else(|| text.into_owned()),
            _ => String::new(),
        };
        Val::Str(Cow::Owned(result))
    }

    fn generated_english_list(&self, list: &Val<'a>, quoted: bool) -> Val<'a> {
        let len = self.records.list_len(list);
        let mut out = String::new();
        for at in 0..len {
            if at > 0 {
                out.push_str(if at + 1 == len {
                    if len == 2 { " and " } else { ", and " }
                } else {
                    ", "
                });
            }
            if quoted {
                out.push('"');
            }
            out.push_str(&self.text(&self.records.list_item(list, at)));
            if quoted {
                out.push('"');
            }
        }
        Val::Str(Cow::Owned(out))
    }

    fn generated_sequence(&mut self, op: &str, args: &[GeneratedExpr]) -> Val<'a> {
        match op {
            "add" => {
                let mut sum = 0;
                for arg in args {
                    let value = arg(self);
                    if value.is_null() {
                        return Val::Null;
                    }
                    sum += self.number(&value);
                }
                Val::Num(sum)
            }
            "concat" => {
                let mut out = String::new();
                for arg in args {
                    let value = arg(self);
                    out.push_str(&self.text(&value));
                }
                Val::Str(Cow::Owned(out))
            }
            _ => Val::Null,
        }
    }

    fn generated_slice(
        &mut self,
        text: GeneratedExpr,
        from: GeneratedExpr,
        to: Option<GeneratedExpr>,
    ) -> Val<'a> {
        let text = text(self);
        let text = self.text(&text);
        let from = from(self);
        let from = self.number(&from).max(0) as usize;
        let to = match to {
            Some(to) => {
                let value = to(self);
                self.number(&value).max(0) as usize
            }
            None => text.len(),
        };
        let range = from.min(text.len())..to.min(text.len());
        Val::Str(match text {
            Cow::Borrowed(s) => Cow::Borrowed(s.get(range).unwrap_or("")),
            Cow::Owned(s) => Cow::Owned(s.get(range).unwrap_or("").to_owned()),
        })
    }

    fn generated_scan(
        &mut self,
        op: &str,
        list: GeneratedExpr,
        test: GeneratedExpr,
        from: u64,
        field: &[Seg],
    ) -> Val<'a> {
        let list = list(self);
        let before = self.item.take();
        let mut count = 0;
        let mut found = Val::Null;
        for at in from as usize..self.records.list_len(&list) {
            self.item = Some(self.records.list_item(&list, at));
            if truth(&test(self)) {
                count += 1;
                found = self.item.clone().unwrap_or(Val::Null);
                if op != "count" {
                    break;
                }
            }
        }
        self.item = before;
        match op {
            "some" => Val::Bool(count > 0),
            "count" => Val::num(count),
            "find" => {
                if field.is_empty() {
                    found
                } else {
                    resolve_from(self.records, found, field)
                }
            }
            _ => Val::Null,
        }
    }

    fn generated_run(&self, name: &str) -> Val<'a> {
        match name {
            "extensions" => self.records.extensions(),
            "id_extensions" => self.records.id_extensions(),
            _ => Val::Null,
        }
    }

    fn generated_matches(
        &mut self,
        subject: GeneratedExpr,
        pattern: Option<&Pattern>,
        base: Option<&[Seg]>,
    ) -> Val<'a> {
        let Some(pattern) = pattern else {
            return Val::Bool(false);
        };
        let value = subject(self);
        let Some(haystack) = self.str_of(&value) else {
            return Val::Bool(false);
        };
        if pattern.strip_quotes && !haystack.contains('\n') {
            let (start, end) = strip_quotes(haystack);
            self.spans.clear();
            self.spans
                .extend(pattern.groups.iter().map(|&(name, _)| (name, start, end)));
            self.base = base.map_or(0, |path| self.number(&self.resolve(path)).max(0) as usize);
            return Val::Bool(true);
        }
        if !pattern.may_match(haystack) {
            return Val::Bool(false);
        }
        let (prefix, haystack) = pattern.capture_input(haystack);
        let found = pattern.re.is_match(haystack);
        if pattern.groups.is_empty() || !found {
            return Val::Bool(found);
        }
        let Some(found) = pattern.re.captures(haystack) else {
            return Val::Bool(false);
        };
        self.spans.clear();
        for &(name, index) in &pattern.groups {
            if let Some(span) = found.get(index) {
                self.spans.push((name, prefix + span.start(), prefix + span.end()));
            }
        }
        self.base = base.map_or(0, |path| self.number(&self.resolve(path)).max(0) as usize);
        Val::Bool(true)
    }

    fn generated_lookup(&mut self, lookup: &GeneratedLookup) -> Val<'a> {
        let over = match lookup.over {
            "inline" => LookupOver::Inline,
            "id" => LookupOver::Id,
            "line" => LookupOver::Line,
            _ => LookupOver::Block,
        };
        let sought = lookup.value.map_or(Val::Null, |value| value(self));
        let key = self.key_of(&sought);
        if let Some(guard) = &lookup.guard {
            let miss = (guard.miss)(self);
            if key != self.key_of(&miss) {
                return self.generated_guarded_lookup(lookup, guard, over, &key);
            }
        }
        if lookup.indexed {
            self.generated_indexed_lookup(lookup, over, &key, lookup.field)
        } else {
            self.generated_scan_lookup(lookup, over, &key, lookup.field)
        }
    }

    fn generated_lookup_record(over: LookupOver, at: u32) -> Val<'a> {
        match over {
            LookupOver::Block | LookupOver::Inline => Val::Rec(at),
            LookupOver::Id => Val::IdRec(at),
            LookupOver::Line => Val::Line(at),
        }
    }

    fn generated_indexed_lookup(
        &mut self,
        lookup: &GeneratedLookup,
        over: LookupOver,
        key: &LookupKey,
        field: &[Seg],
    ) -> Val<'a> {
        self.build_generated_index(lookup.site, over, lookup.types, lookup.key);
        if lookup.all {
            return Val::List(
                self.records
                    .lookup_all(lookup.site, key)
                    .into_iter()
                    .map(|at| {
                        resolve_from(self.records, Self::generated_lookup_record(over, at), field)
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let (start, side) = self.generated_lookup_place(lookup);
        self.records
            .lookup_at(lookup.site, key, start, side)
            .map_or(Val::Null, |at| {
                resolve_from(self.records, Self::generated_lookup_record(over, at), field)
            })
    }

    fn build_generated_index(
        &mut self,
        site: usize,
        over: LookupOver,
        types: &[&str],
        key: Option<GeneratedExpr>,
    ) {
        if !self.records.has_lookup(site) {
            let saved_item = self.item.take();
            let saved_spans = std::mem::take(&mut self.spans);
            let mut index = LookupIndex::default();
            for (at, start) in self.records.lookup_records(over, types) {
                self.item = Some(Self::generated_lookup_record(over, at));
                let value = key.map_or(Val::Null, |key| key(self));
                index
                    .keys
                    .entry(self.key_of(&value))
                    .or_default()
                    .push((start, at));
            }
            self.item = saved_item;
            self.spans = saved_spans;
            self.records.store_lookup(site, index);
        }
    }

    fn generated_guarded_lookup(
        &mut self,
        lookup: &GeneratedLookup,
        guard: &GeneratedGuard,
        over: LookupOver,
        key: &LookupKey,
    ) -> Val<'a> {
        self.build_generated_index(guard.site, over, lookup.types, Some(guard.key));
        let context = guard
            .context
            .iter()
            .map(|part| {
                let value = part(self);
                matches!(value, Val::Null | Val::Bool(_) | Val::Num(_) | Val::Str(_))
                    .then(|| LookupKey::of(&value))
            })
            .collect::<Option<Vec<_>>>();
        let memo = context.map(|tag| (guard.site, key.clone(), tag));
        let cached = memo
            .as_ref()
            .and_then(|tag| self.records.guarded_found(tag));
        let found =
            cached.unwrap_or_else(|| self.generated_guarded_candidates(guard, over, key, memo));
        if lookup.all {
            return Val::List(
                found
                    .iter()
                    .map(|&(_, at)| {
                        resolve_from(
                            self.records,
                            Self::generated_lookup_record(over, at),
                            lookup.field,
                        )
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let (start, side) = self.generated_lookup_place(lookup);
        pick(&found, start, side).map_or(Val::Null, |at| {
            resolve_from(
                self.records,
                Self::generated_lookup_record(over, at),
                lookup.field,
            )
        })
    }

    fn generated_guarded_candidates(
        &mut self,
        guard: &GeneratedGuard,
        over: LookupOver,
        key: &LookupKey,
        memo: Option<(usize, LookupKey, Vec<LookupKey>)>,
    ) -> std::rc::Rc<[(usize, u32)]> {
        let saved_item = self.item.take();
        let mut found = self.records.lookup_list(guard.site, key);
        found.retain(|&(_, at)| {
            self.item = Some(Self::generated_lookup_record(over, at));
            truth(&(guard.test)(self))
        });
        self.item = saved_item;
        let found: std::rc::Rc<[_]> = found.into();
        if let Some(tag) = memo {
            self.records.store_guarded(tag, std::rc::Rc::clone(&found));
        }
        found
    }

    fn generated_scan_lookup(
        &mut self,
        lookup: &GeneratedLookup,
        over: LookupOver,
        key: &LookupKey,
        field: &[Seg],
    ) -> Val<'a> {
        let saved_item = self.item.take();
        let saved_spans = self.spans.clone();
        let mut found = Vec::new();
        for (at, start) in self.records.lookup_records(over, lookup.types) {
            self.item = Some(Self::generated_lookup_record(over, at));
            let value = lookup.key.map_or(Val::Null, |key| key(self));
            if self.key_of(&value) == *key {
                found.push((start, at));
            }
        }
        self.item = saved_item;
        self.spans = saved_spans;
        if lookup.all {
            return Val::List(
                found
                    .into_iter()
                    .map(|(_, at)| {
                        resolve_from(self.records, Self::generated_lookup_record(over, at), field)
                    })
                    .collect::<Vec<_>>()
                    .into(),
            );
        }
        let (start, side) = self.generated_lookup_place(lookup);
        pick(&found, start, side).map_or(Val::Null, |at| {
            resolve_from(self.records, Self::generated_lookup_record(over, at), field)
        })
    }

    fn generated_lookup_place(&mut self, lookup: &GeneratedLookup) -> (usize, i8) {
        let from = match lookup.from {
            Some(from) => from(self),
            None => self.records.subject_field(&self.subject, F::Start),
        };
        let start = self.number(&from).max(0) as usize;
        (start, lookup.side)
    }
}

pub(super) fn truth(value: &Val<'_>) -> bool {
    match value {
        Val::Null => false,
        Val::Bool(b) => *b,
        Val::Num(n) => *n != 0,
        Val::Str(s) => !s.is_empty(),
        Val::Id(id) => id.is_some(),
        _ => true,
    }
}

fn fold_space_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending = false;
    for ch in text.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r') {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(ch);
        }
    }
    out
}

