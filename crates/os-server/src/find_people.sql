select cards.signed, accounts.login from cards
left join accounts on accounts.key = cards.key
where not exists (
  select 1 from json_each(?1) as word
  where instr(cards.words || ' ' || lower(coalesce(accounts.login, '')), word.value) = 0
)
order by
  -- Whose handle or account it is, then those with a name that begins like this.
  cards.handle = ?2 or lower(coalesce(accounts.login, '')) = ?2 desc,
  instr(' ' || cards.words || ' ' || lower(coalesce(accounts.login, '')), ' ' || ?2) > 0 desc,
  cards.handle
limit 20
