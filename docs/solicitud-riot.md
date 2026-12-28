# Solicitud de clave personal

En <https://developer.riotgames.com>: inicia sesión, elige **Register Product** y luego **Personal API Key**. Pega este texto:

> **Name:** Draftero
>
> **Description:** Private, non-commercial Windows desktop app used only by me. It is not distributed and has no ads or monetization.
>
> It aggregates ranked Solo/Duo matches from LA1 and LA2 into local statistics (champion, role, matchup, runes and items). No player names are stored and no player profiles are shown. During champion select it shows several champion options with reasons, never a single instruction. It does not compute MMR/ELO, does not identify hidden players and does not track enemy cooldowns.
>
> **Riot API endpoints:** league-v4 entries by queue/tier/division; match-v5 ids by puuid, match and timeline.
>
> **League Client API (read):** gameflow phase and session, champ-select session and pickable champion ids, current summoner, local champion mastery, end-of-game stats block, rune pages and inventory, item sets.
>
> **League Client API (write, only after I click a button):** create or update one rune page owned by the app (`/lol-perks/v1/pages`, `/lol-perks/v1/currentpage`), save item sets owned by the app (`/lol-item-sets/v1/item-sets/{summonerId}/sets`), and set my two summoner spells (`PATCH /lol-champ-select/v1/session/my-selection`). It never accepts, picks or bans.
>
> **Question:** Are these user-initiated writes acceptable for a personal product? If not, I will remove them and keep the app read-only.

Mientras esperas puedes usar la clave de desarrollo del mismo portal; caduca cada 24 horas. En diciembre de 2026 Riot avisó de esperas largas para las solicitudes y de cambios en los endpoints de las claves personales.
