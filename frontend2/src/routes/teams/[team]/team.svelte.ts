import { invalidateAll } from "$app/navigation";
import {
  apiErrorMessage,
  type ApiClient,
  type TeamMemberResponse,
  type TeamSummary,
} from "#lib/api.js";
import type { Session } from "#lib/session.svelte.js";
import { teamDetails, teamForm, type TeamFormValues } from "#lib/teams.js";

export type Confirmation =
  | "disband"
  | "reactivate"
  | "remove"
  | "leave"
  | "transfer"
  | "promote"
  | "demote";

/**
 * Everything a team page can change: the edit draft, the confirmation in
 * progress and the messages they leave. The page keeps its markup; this keeps
 * the logic.
 */
export class TeamPage {
  readonly #data: () => { team: TeamSummary; members: TeamMemberResponse[] };
  readonly #api: ApiClient;
  readonly #session: Session;

  draft = $state<TeamFormValues | null>(null);
  pending = $state(false);
  error = $state("");
  notice = $state("");
  inviteOpen = $state(false);
  confirmation = $state<Confirmation | null>(null);
  target = $state<TeamMemberResponse | null>(null);
  transferId = $state("");
  confirmError = $state("");

  constructor(
    data: () => { team: TeamSummary; members: TeamMemberResponse[] },
    api: ApiClient,
    session: Session,
  ) {
    this.#data = data;
    this.#api = api;
    this.#session = session;
  }

  get team() {
    return this.#data().team;
  }
  get members() {
    return this.#data().members;
  }

  ownMembership = $derived.by(() =>
    this.members.find(
      (member) => member.player.id === this.#session.player?.id,
    ),
  );
  owner = $derived(this.ownMembership?.role === "owner");
  ownerCount = $derived.by(
    () => this.members.filter((member) => member.role === "owner").length,
  );
  dirty = $derived.by(
    () =>
      this.draft !== null &&
      JSON.stringify(this.draft) !== JSON.stringify(teamForm(this.team)),
  );
  transferOptions = $derived.by(() =>
    this.members
      .filter((member) => member.player.id !== this.#session.player?.id)
      .map((member) => ({
        value: String(member.player.id),
        label: member.player.lfs_username,
      })),
  );

  #headers() {
    return { "X-CSRF-Token": this.#session.me.csrf_token };
  }

  /** Forget everything in progress, as when moving to another team. */
  reset() {
    this.draft = null;
    this.inviteOpen = false;
    this.confirmation = null;
    this.error = "";
    this.notice = "";
  }

  edit() {
    this.draft = teamForm(this.team);
    this.error = "";
    this.notice = "";
  }

  cancel() {
    this.draft = null;
    this.error = "";
  }

  async #refresh(message: string) {
    this.notice = message;
    try {
      await invalidateAll();
    } catch {
      this.error = `${message} Reload the page to see the updated team.`;
    }
  }

  async save() {
    if (!this.draft || this.pending) return;
    this.pending = true;
    this.error = "";
    this.notice = "";
    try {
      await this.#api.teams.updateTeam({
        id: this.team.id,
        ...this.#headers(),
        body: teamDetails(this.draft),
      });
      this.draft = null;
      await this.#refresh("Team details saved.");
    } catch (cause) {
      this.error = apiErrorMessage(cause);
    } finally {
      this.pending = false;
    }
  }

  confirm(action: Confirmation, member: TeamMemberResponse | null = null) {
    this.confirmation = action;
    this.target = member;
    this.confirmError = "";
    this.transferId = member ? String(member.player.id) : "";
  }

  async perform() {
    const confirmation = this.confirmation;
    if (this.pending || !confirmation) return;
    const team = this.team;
    const target = this.target;
    this.pending = true;
    this.confirmError = "";
    this.error = "";
    this.notice = "";
    try {
      let message = "";
      if (confirmation === "disband" || confirmation === "reactivate") {
        const status = confirmation === "disband" ? "disbanded" : "active";
        await this.#api.teams.setTeamStatus({
          id: team.id,
          ...this.#headers(),
          status,
        });
        message =
          status === "active"
            ? "Team reactivated. Applications remain closed."
            : "Team disbanded. Invite links have been revoked.";
      } else if (confirmation === "promote" || confirmation === "demote") {
        if (!target) return;
        const role = confirmation === "promote" ? "owner" : "member";
        await this.#api.teams.setTeamMemberRole({
          id: team.id,
          player_id: target.player.id,
          ...this.#headers(),
          role,
        });
        message =
          role === "owner"
            ? `${target.player.lfs_username} is now an owner.`
            : `${target.player.lfs_username} is now a member. Invite links have been revoked.`;
      } else if (confirmation === "transfer") {
        if (!this.transferId) return;
        await this.#api.teams.transferTeamOwnership({
          id: team.id,
          ...this.#headers(),
          player_id: Number(this.transferId),
        });
        message =
          "Ownership transferred. You are now a member. Invite links have been revoked.";
      } else {
        const playerId =
          confirmation === "leave"
            ? this.#session.player?.id
            : target?.player.id;
        if (!playerId) return;
        await this.#api.teams.removeTeamMember({
          id: team.id,
          player_id: playerId,
          ...this.#headers(),
        });
        message =
          confirmation === "leave" ? "You left the team." : "Member removed.";
      }
      this.confirmation = null;
      await this.#refresh(message);
    } catch (cause) {
      this.confirmError = apiErrorMessage(cause);
    } finally {
      this.pending = false;
    }
  }
}
