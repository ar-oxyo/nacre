//! Contrat commun : un module produit une [`Card`](crate::state::Card), jamais de pixels.
//! Les modules intégrés sont des fonctions ; les modules tiers passent par [`crate::api`].

pub mod external;
pub mod syncline;
pub mod tekboard;
