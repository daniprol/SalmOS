-- After listed.sql.
  and not exists (select 1 from json_each(?1) as word where instr(words, word.value) = 0)
  and (?2 = '' or kind = ?2)
  and (?3 = '' or instr(words, ?3) > 0)
  and (?5 = 1 or kind <> 'skill')
  -- SalmOS 0.4.0 only understands `owner/repo`, see `Search::folders`. A word in `may` that it doesn't know would make
  -- it refuse the whole list.
  and (?4 = 1 or repo not like '%/%/%' and json_extract(listing, '$.repo') not like '%@%'
    and instr(listing, '"site:*"') = 0)
