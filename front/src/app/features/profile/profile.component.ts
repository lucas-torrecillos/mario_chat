import { Component, OnInit, inject } from '@angular/core';
import { AuthService } from '../../core/services/auth.service';
import { getAvatarByKey } from '../../core/models/avatars';

@Component({
  selector: 'app-profile',
  standalone: true,
  styleUrl: './profile.component.css',
  template: `
    <div class="top-brand">
      <span class="brand-badge" aria-hidden="true">M</span>
      <span>Mario Chat</span>
    </div>

    <section class="profile-card">
      <header class="profile-header">
        <h1>Profil</h1>
        <p class="subtitle">Informations de ton compte</p>
      </header>

      @if (authService.currentUser(); as user) {
        @let avatar = getAvatar(user.avatar_key);

        <div class="avatar-preview">
          <img
            class="avatar-img"
            [src]="avatar.src"
            [alt]="'Avatar de ' + avatar.label"
            (error)="onAvatarError($event)"
          />
          <span class="avatar-name">{{ avatar.label }}</span>
        </div>

        <div class="profile-details">
          <div class="info-row">
            <span class="info-label">Pseudo</span>
            <span class="info-value">{{ user.username }}</span>
          </div>
          <div class="info-row">
            <span class="info-label">Email</span>
            <span class="info-value">{{ user.email }}</span>
          </div>
          <div class="info-row">
            <span class="info-label">Avatar</span>
            <span class="info-value">{{ avatar.label }} </span>
          </div>
          <div class="info-row">
            <span class="info-label">ID</span>
            <span class="info-value">{{ user.id }}</span>
          </div>
        </div>
      } @else {
        <p class="loading-text">Chargement du profil...</p>
      }

      <button class="logout-btn" type="button" (click)="logout()">Se déconnecter</button>
    </section>
  `,
})
export class ProfileComponent implements OnInit {
  readonly authService = inject(AuthService);

  protected readonly getAvatar = getAvatarByKey;

  ngOnInit(): void {
    if (!this.authService.currentUser()) {
      this.authService.loadMe().subscribe();
    }
  }

  onAvatarError(event: Event): void {
    const img = event.target as HTMLImageElement | null;
    const defaultSrc = getAvatarByKey(null).src;
    if (img && !img.src.endsWith(defaultSrc)) {
      img.src = defaultSrc;
    }
  }

  logout(): void {
    this.authService.logout();
  }
}
