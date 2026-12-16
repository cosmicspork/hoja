<script lang="ts">
  import ProseEditor from './ProseEditor.svelte';
  import type { FieldConfig, HojaRecord, TypeConfig } from './lib/api';
  import { recordLabel, titleOf } from './lib/views';

  let { name, field, value = $bindable(), config, records = [], disabled = false, invalid = false }: {
    name: string;
    field: FieldConfig;
    value: string | boolean;
    config: TypeConfig;
    records?: HojaRecord[];
    disabled?: boolean;
    invalid?: boolean;
  } = $props();

  const id = `field-${Math.random().toString(36).slice(2, 10)}`;
  const note = `${id}-note`;
  const aria = $derived(invalid ? { 'aria-invalid': 'true' as const, 'aria-describedby': note } : {});
  const choices = $derived(field.type === 'ref' ? records.filter(r => r.kind === field.ref_kind && !r.deleted) : []);
</script>

<div class="field" class:wide={field.type === 'text' || field.type === 'list'}>
  <label class="lbl-caps flabel" for={id}>
    {titleOf(name, field)}
    {#if field.required}<span class="required" title="Required">*</span>{/if}
    {#if field.person_only}<span class="badge person" title="Agents can neither write nor suggest this field">yours only</span>{/if}
  </label>
  {#if field.type === 'text'}
    <ProseEditor {id} bind:value {disabled} {invalid} describedby={invalid ? note : undefined} />
  {:else if field.type === 'tags' || field.type === 'list'}
    <textarea class="input" {id} rows="3" bind:value {disabled} {...aria} placeholder={field.type === 'tags' ? 'one per line or comma-separated' : 'one per line'}></textarea>
  {:else if field.type === 'enum'}
    <select class="select" {id} bind:value {disabled} {...aria}>
      <option value="">(none)</option>
      {#each field.options ?? [] as option (option)}<option value={option}>{titleOf(option)}</option>{/each}
    </select>
  {:else if field.type === 'ref'}
    <select class="select" {id} bind:value {disabled} {...aria}>
      <option value="">(none)</option>
      {#each choices as record (record.id)}<option value={record.id}>{recordLabel(config, record)}</option>{/each}
    </select>
  {:else if field.type === 'bool'}
    <input class="ck" {id} type="checkbox" checked={value === true} onchange={e => value = e.currentTarget.checked} {disabled} {...aria} />
  {:else}
    <input class="input{field.type === 'date' ? ' mono' : ''}" {id} type="text" bind:value {disabled} {...aria} placeholder={field.type === 'date' ? 'YYYY, YYYY-MM or YYYY-MM-DD' : ''} />
  {/if}
  {#if invalid}<small class="note crit" id={note}>Required.</small>{/if}
  {#if field.help}<small>{field.help}</small>{/if}
</div>
