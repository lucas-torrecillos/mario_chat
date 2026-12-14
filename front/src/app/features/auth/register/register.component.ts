import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { finalize } from 'rxjs';
import { AuthService } from '../../../core/services/auth.service';

@Component({
  selector: 'app-register',
  standalone: true,
  imports: [FormsModule, RouterLink],
  styleUrl: './register.component.css',
  template: `
    <div class="top-brand">
      <span class="brand-badge" aria-hidden="true">M</span>
      <span>Mario Chat</span>
    </div>

    <section class="auth-card">
      <header class="card-header">
        <h1>Créer un compte</h1>
        <p class="subtitle">Rejoins l'aventure Mario Chat dès maintenant.</p>
      </header>

      <form class="auth-form" (ngSubmit)="onSubmit()">
        <div class="form-field">
          <label for="reg-username">
            NOM D'UTILISATEUR <span class="required">*</span>
          </label>
          <input
            id="reg-username"
            type="text"
            name="username"
            [(ngModel)]="username"
            required
          />
        </div>

        <div class="form-field">
          <label for="reg-email">
            E-MAIL <span class="required">*</span>
          </label>
          <input
            id="reg-email"
            type="email"
            name="email"
            [(ngModel)]="email"
            required
          />
        </div>

        <div class="form-field">
          <label for="reg-password">
            MOT DE PASSE <span class="required">*</span>
          </label>
          <input
            id="reg-password"
            type="password"
            name="password"
            [(ngModel)]="password"
            required
          />
        </div>

        <div class="form-field">
          <label for="reg-avatar">AVATAR</label>
          <select id="reg-avatar" name="avatarKey" [(ngModel)]="avatarKey">
            <option value="mario_default">Mario</option>
            <option value="luigi">Luigi</option>
            <option value="peach">Peach</option>
            <option value="toad">Toad</option>
          </select>
        </div>

        @if (errorMessage()) {
          <p class="error-msg" role="alert">{{ errorMessage() }}</p>
        }

        <button class="submit-btn" type="submit" [disabled]="loading()">
          {{ loading() ? 'Inscription...' : "S'inscrire" }}
        </button>
      </form>

      <p class="login-link">
        Déjà un compte ? <a routerLink="/login">Se connecter</a>
      </p>
    </section>
  `,
})
export class RegisterComponent {
  private readonly authService = inject(AuthService);
  private readonly router = inject(Router);

  username = '';
  email = '';
  password = '';
  avatarKey = 'mario_default';
  readonly loading = signal(false);
  readonly errorMessage = signal<string | null>(null);

  onSubmit(): void {
    if (!this.username || !this.email || !this.password) {
      this.errorMessage.set('Veuillez remplir tous les champs obligatoires.');
      return;
    }

    this.loading.set(true);
    this.errorMessage.set(null);

    this.authService
      .register({
        username: this.username,
        email: this.email,
        password: this.password,
        avatar_key: this.avatarKey,
      })
      .pipe(finalize(() => this.loading.set(false)))
      .subscribe({
            next: () => this.router.navigate(['/chat']),
        error: (err) => {
          this.errorMessage.set(
            err?.error?.message ?? "Erreur lors de l'inscription."
          );
        },
      });
  }
}
