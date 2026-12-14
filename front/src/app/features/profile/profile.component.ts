import { Component, OnInit, inject } from '@angular/core';
import { AuthService } from '../../core/services/auth.service';

@Component({
  selector: 'app-profile',
  standalone: true,
  template: `
    <section class="profile-card">
      <h1>Profil</h1>

      @if (authService.currentUser(); as user) {
        <p><strong>Pseudo :</strong> {{ user.username }}</p>
        <p><strong>Email :</strong> {{ user.email }}</p>
        <p><strong>Avatar :</strong> {{ user.avatar_key }}</p>
        <p><strong>ID :</strong> {{ user.id }}</p>
      } @else {
        <p>Chargement du profil...</p>
      }

      <button type="button" (click)="logout()">Se déconnecter</button>
    </section>
  `,
})
export class ProfileComponent implements OnInit {
  readonly authService = inject(AuthService);

  ngOnInit(): void {
    if (!this.authService.currentUser()) {
      this.authService.loadMe().subscribe();
    }
  }

  logout(): void {
    this.authService.logout();
  }
}
