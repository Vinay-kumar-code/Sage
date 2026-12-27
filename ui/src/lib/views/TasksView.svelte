<script lang="ts">
  import type { ApprovalRequest, HermesRunRecord, TaskRun } from '../types';

  interface Props {
    tasks: TaskRun[];
    hermesRuns: HermesRunRecord[];
    approvals: ApprovalRequest[];
    emergencyStopped: boolean;
    onEmergencyStop: () => void;
    onResumeStop: () => void;
    onDecideApproval: (apr: ApprovalRequest, decision: 'allow_once' | 'skip' | 'deny') => void;
    onManageHermes: (id:string,action:string,input?:string,approvalId?:string) => Promise<void>;
  }

  let {
    tasks,
    hermesRuns,
    approvals,
    emergencyStopped,
    onEmergencyStop,
    onResumeStop,
    onDecideApproval,
    onManageHermes
  }: Props = $props();
  let guidance = $state<Record<string,string>>({});
  const ended = (status:string) => ['completed','failed','cancelled','interrupted','stopped'].includes(status);
</script>

<div class="stack">
  <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
    <div>
      <h2 style="margin:0;">Tasks & Approvals</h2>
      <p class="subtle" style="margin:2px 0 0;">Local runs and delegated Hermes jobs stay separate from completed steps.</p>
    </div>
    <div class="row">
      {#if emergencyStopped}
        <button class="btn btn-primary" onclick={onResumeStop}>Clear emergency stop</button>
      {/if}
      <button class="btn btn-danger" onclick={onEmergencyStop}>Emergency stop (Ctrl+Alt+End)</button>
    </div>
  </div>

  {#if approvals.length > 0}
    <section class="card" style="border-color:rgba(240,180,73,0.5);">
      <h3 style="margin:0 0 10px;">Pending approvals ({approvals.length})</h3>
      <div class="stack-sm">
        {#each approvals as apr}
          <div class="row" style="justify-content:space-between; flex-wrap:wrap; padding:8px 0; border-top:1px solid var(--border);">
            <div>
              <strong>{apr.title}</strong>
              <div class="subtle">{apr.preview}</div>
            </div>
            <div class="row">
              <button class="btn btn-sm" onclick={() => onDecideApproval(apr, 'skip')}>Skip</button>
              <button class="btn btn-sm btn-danger" onclick={() => onDecideApproval(apr, 'deny')}>Deny</button>
              <button class="btn btn-sm btn-primary" onclick={() => onDecideApproval(apr, 'allow_once')}>Allow once</button>
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <section class="card">
    <h3 style="margin:0 0 10px;">Local task runs</h3>
    {#if tasks.length === 0}
      <p class="muted" style="margin:0;">No task runs yet. Start a timer or ask Sage to save a note.</p>
    {:else}
      <div class="stack-sm">
        {#each tasks as run}
          <div class="run-box">
            <div class="row" style="justify-content:space-between;">
              <strong>{run.title}</strong>
              <span class="badge badge-accent">{run.status}</span>
            </div>
            {#each run.steps as step}
              <div class="step-line">
                <span class="badge">{step.status}</span>
                <span>{step.seq}. {step.title}</span>
                <span class="subtle">{step.detail}</span>
              </div>
            {/each}
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="card">
    <h3 style="margin:0 0 10px;">Hermes delegated runs</h3>
    {#if hermesRuns.length === 0}
      <p class="muted" style="margin:0;">No Hermes jobs yet. Configure Hermes under Connections to delegate long-running work.</p>
    {:else}
      <div class="stack-sm">
        {#each hermesRuns as hr (hr.localRequestId)}
          <div class="run-box">
            <div class="row" style="justify-content:space-between; flex-wrap:wrap;">
              <div>
                <strong>{hr.instruction}</strong>
                <div class="subtle mono">{hr.profile} · {hr.remoteRunId ?? 'unsubmitted'} · seq {hr.lastEventSeq}</div>
              </div>
              <div class="row">
                <span class="badge">{hr.status}</span>
                {#if !ended(hr.status)}
                  <button class="btn btn-sm" onclick={() => onManageHermes(hr.localRequestId,'check')}>Check</button>
                  <button class="btn btn-sm btn-danger" onclick={() => onManageHermes(hr.localRequestId,'stop')}>Stop</button>
                {/if}
              </div>
            </div>
            {#if hr.approval && !ended(hr.status)}
              <div class="stack-sm">
                <strong>Hermes requests approval</strong>
                <pre class="out-box">{hr.approval.command || hr.approval.description || JSON.stringify(hr.approval,null,2)}</pre>
                <div class="row-wrap">
                  <button class="btn btn-sm" onclick={() => onManageHermes(hr.localRequestId,'respond_approval','deny',hr.approval?.request_id)}>Deny</button>
                  <button class="btn btn-sm btn-primary" onclick={() => onManageHermes(hr.localRequestId,'respond_approval','once',hr.approval?.request_id)}>Allow once</button>
                </div>
              </div>
            {:else if hr.remoteRunId && !ended(hr.status)}
              <div class="row">
                <input class="input" placeholder="Add guidance to this task" bind:value={guidance[hr.localRequestId]} />
                <button class="btn btn-sm" disabled={!guidance[hr.localRequestId]?.trim()} onclick={async () => {
                  await onManageHermes(hr.localRequestId,'steer',guidance[hr.localRequestId]);
                  guidance[hr.localRequestId] = '';
                }}>Steer</button>
              </div>
            {/if}
            {#if hr.outputText}
              <pre class="out-box">{hr.outputText}</pre>
            {/if}
            {#if hr.errorText}
              <div class="subtle" style="color:var(--danger);">{hr.errorText}</div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </section>
</div>

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; }
  .stack-sm { display: flex; flex-direction: column; gap: 10px; }
  .run-box { padding: 10px; border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-panel); display: flex; flex-direction: column; gap: 6px; }
  .step-line { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: 13px; }
  .out-box { margin: 4px 0 0; padding: 8px; background: var(--bg-elevated); border-radius: 6px; white-space: pre-wrap; font-size: 12px; }
</style>
