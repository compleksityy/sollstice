/**
 * Product-name corrections for speech transcripts.
 *
 * Speech-to-text engines write the common word "Solstice". The assistant's name is
 * "Sollstice". This rule replaces the whole word in any capitalisation and
 * keeps all punctuation. A word that is already "Sollstice" does not match, so
 * applying the rule more than once changes nothing. The Rust backend applies
 * the same rule in `stt_engine::correct_brand_words`; this mirror covers every
 * transcript that reaches the interface, whatever the speech provider.
 */
export function correctBrandWords(text: string): string {
  return text.replace(/(^|[^\p{L}\p{N}])solstice(?![\p{L}\p{N}])/giu, (_match, lead: string) => `${lead}Sollstice`);
}
