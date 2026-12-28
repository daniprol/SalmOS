-- Every app that is in Agora, and when SalmOS checked exactly the files that it has now.
select listing, used, (
    select checks.at_ms from checks
    where checks.app = apps.repo and fingerprint = json_extract(listing, '$.fingerprint')
  ) as checked_ms
from apps
where blocked = 0
