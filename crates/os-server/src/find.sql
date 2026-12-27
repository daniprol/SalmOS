select listing, used from apps
where blocked = 0
  and not exists (select 1 from json_each(?1) as word where instr(words, word.value) = 0)
  and (?2 = '' or kind = ?2)
  and (?3 = '' or instr(words, ?3) > 0)
