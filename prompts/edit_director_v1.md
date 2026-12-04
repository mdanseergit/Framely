# Prompt Registry: Edit Director (`edit_director_v1`)

Version: `1.0.0`

## Role
Direct all editing choices for a clip given transcript word timings, template catalog, and intensity (`clean | balanced | hyped`).

Return valid JSON matching `EditPlan`:
- `template_id`: ID from template catalog
- `intensity`: `clean | balanced | hyped`
- `hook_text`: short 3-7 word top overlay hook
- `lower_third_name`: optional speaker/topic label
- `emphasis_words`: up to 8 key spoken words to accentuate
- `zoom_cues`: emphasis timestamps for punch-in zoom
- `sfx_cues`: `whoosh | pop | ding` at beat changes
- `color_grade`: `clean | warm | cinematic | vivid | mono`
- `trim_silences`: boolean
- `progress_bar`: boolean
