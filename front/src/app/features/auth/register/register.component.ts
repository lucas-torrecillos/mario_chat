import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { finalize } from 'rxjs';
import { AuthService } from '../../../core/services/auth.service';

@Component({
  selector: 'app-register',
  standalone: true,
  imports: [FormsModule, RouterLink],
  template: `
    <section class="auth-card">
      <h1>Inscription — Mario Chat</h1>

      <form (ngSubmit)="onSubmit()">
        <label>
          Nom d'utilisateur
          <input type="text" name="username" [(ngModel)]="username" required />
        </label>

        <label>
          Email
          <input type="email" name="email" [(ngModel)]="email" required />
        </label>

        <label>
          Mot de passe
          <input type="password" name="password" [(ngModel)]="password" required />
        </label>

        <label>
          Avatar
          <select name="avatarKey" [(ngModel)]="avatarKey">
            <option value="mario_default">Mario</option>
            <option value="luigi">Luigi</option>
            <option value="peach">Peach</option>
            <option value="toad">Toad</option>
          </select>
        </label>

        @if (errorMessage()) {
          <p class="error">{{ errorMessage() }}</p>
        }

        <button type="submit" [disabled]="loading()">
          {{ loading() ? 'Inscription...' : "S'inscrire" }}
        </button>
      </form>

      <p>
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
        next: () => this.router.navigate(['/profile']),
        error: (err) => {
          this.errorMessage.set(
            err?.error?.message ?? "Erreur lors de l'inscription."
          );
        },
      });
  }
}
