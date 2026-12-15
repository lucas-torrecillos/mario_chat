import {Routes} from '@angular/router';
import {authGuard} from './core/guards/auth.guard';
import {LoginComponent} from './features/auth/login/login.component';
import {RegisterComponent} from './features/auth/register/register.component';
import {ProfileComponent} from './features/profile/profile.component';
import {ChatComponent} from './features/chat/chat.component';

export const routes: Routes = [
    {path: '', redirectTo: 'login', pathMatch: 'full'},
    {path: 'login', component: LoginComponent},
    {path: 'register', component: RegisterComponent},
    {path: 'profile', component: ProfileComponent, canActivate: [authGuard]},
    {path: 'chat', component: ChatComponent, canActivate: [authGuard]},
    {path: '**', redirectTo: 'login'},
];
